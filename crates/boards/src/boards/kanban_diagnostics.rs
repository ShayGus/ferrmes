//! `hermes_cli.kanban_diagnostics` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban_diagnostics:severity_at_or_above`
fn severity_at_or_above(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let severity = locals.take("severity");
        let threshold = locals.take("threshold");
        if threshold.is_none() {
            return Ok(Val::Bool(true));
        }
        if (!contains(
            world,
            &world
                .look_up("hermes_cli.kanban_diagnostics:SEVERITY_ORDER")
                .await?,
            &severity,
        )
        .await?)
            || (!contains(
                world,
                &world
                    .look_up("hermes_cli.kanban_diagnostics:SEVERITY_ORDER")
                    .await?,
                &threshold,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            ordered(
                world,
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.kanban_diagnostics:SEVERITY_ORDER")
                            .await?,
                        "index",
                        Args::new([severity.clone()]),
                    )
                    .await?,
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.kanban_diagnostics:SEVERITY_ORDER")
                            .await?,
                        "index",
                        Args::new([threshold.clone()]),
                    )
                    .await?,
                std::cmp::Ordering::is_ge,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.kanban_diagnostics:DiagnosticAction.to_dict`
fn diagnostic_action_to_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "hermes_cli.kanban_diagnostics:asdict",
            Args::new([this.clone()]),
        )
        .await
    })
}

/// `hermes_cli.kanban_diagnostics:Diagnostic.to_dict`
fn diagnostic_to_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "hermes_cli.kanban_diagnostics:asdict",
            Args::new([this.clone()]),
        )
        .await
    })
}

/// `hermes_cli.kanban_diagnostics:_task_field`
fn task_field(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let name = locals.take("name");
        let default = locals.take("default");
        if task.is_none() {
            return Ok(default.clone());
        }
        let mut done_1 = block(async {
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([task.clone(), text("keys")]),
                    )
                    .await?,
                )
                .await?
                && (contains(
                    world,
                    &world.call(&task, "keys", Args::default()).await?,
                    &name,
                )
                .await?)
            {
                return Ok(Flow::Return(item(world, &task, &name).await?));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if world
            .is_instance(&task, &world.name("builtins:dict")?)
            .await?
        {
            return world
                .call(&task, "get", Args::new([name.clone(), default.clone()]))
                .await;
        }
        call(
            world,
            "builtins:getattr",
            Args::new([task.clone(), name.clone(), default.clone()]),
        )
        .await
    })
}

/// `hermes_cli.kanban_diagnostics:_parse_payload`
fn parse_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ev = locals.take("ev");
        let p = call(
            world,
            "hermes_cli.kanban_diagnostics:_task_field",
            Args::new([ev.clone(), text("payload"), Val::None]),
        )
        .await?;
        if world.is_instance(&p, &world.name("builtins:dict")?).await? {
            return Ok(p.clone());
        }
        if world.is_instance(&p, &world.name("builtins:str")?).await? {
            let mut done_1 = block(async {
                return Ok(Flow::Return({
                    let first_2 = call(world, "json:loads", Args::new([p.clone()])).await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        NewDict::default().done()
                    }
                }));
            })
            .await;
            if let Err(error_3) = &done_1 {
                let error_3 = error_3.clone();
                if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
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
        }
        Ok(NewDict::default().done())
    })
}

/// `hermes_cli.kanban_diagnostics:_event_kind`
fn event_kind(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ev = locals.take("ev");
        Ok({
            let first_1 = call(
                world,
                "hermes_cli.kanban_diagnostics:_task_field",
                Args::new([ev.clone(), text("kind"), text("")]),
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

/// `hermes_cli.kanban_diagnostics:_event_ts`
fn event_ts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ev = locals.take("ev");
        call(
            world,
            "builtins:int",
            Args::new([{
                let first_1 = call(
                    world,
                    "hermes_cli.kanban_diagnostics:_task_field",
                    Args::new([ev.clone(), text("created_at"), Val::Int(0)]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::Int(0)
                }
            }]),
        )
        .await
    })
}

/// `hermes_cli.kanban_diagnostics:_first_field`
fn first_field(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let primary = locals.take("primary");
        let legacy = locals.take("legacy");
        let default = locals.take("default");
        let v = call(
            world,
            "hermes_cli.kanban_diagnostics:_task_field",
            Args::new([task.clone(), primary.clone(), Val::None]),
        )
        .await?;
        Ok(if !v.is_none() {
            v.clone()
        } else {
            call(
                world,
                "hermes_cli.kanban_diagnostics:_task_field",
                Args::new([task.clone(), legacy.clone(), default.clone()]),
            )
            .await?
        })
    })
}

/// `hermes_cli.kanban_diagnostics:_latest_event_ts`
fn latest_event_ts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let events = locals.take("events");
        let kinds = locals.take("kinds");
        call(
            world,
            "builtins:max",
            Args::new([list({
                let mut all_1 = Vec::new();
                all_1.push(Val::Int(0));
                all_1.extend(
                    world
                        .items(
                            &world
                                .iterator(&list({
                                    let mut all_2 = Vec::new();
                                    let mut each_3 = Each::of(world, &events).await?;
                                    while let Some(thing_4) = each_3.next(world).await? {
                                        let ev = thing_4;
                                        if !(contains(
                                            world,
                                            &kinds,
                                            &call(
                                                world,
                                                "hermes_cli.kanban_diagnostics:_event_kind",
                                                Args::new([ev.clone()]),
                                            )
                                            .await?,
                                        )
                                        .await?)
                                        {
                                            continue;
                                        }
                                        all_2.push(
                                            call(
                                                world,
                                                "hermes_cli.kanban_diagnostics:_event_ts",
                                                Args::new([ev.clone()]),
                                            )
                                            .await?,
                                        );
                                    }
                                    all_2
                                }))
                                .await?,
                        )
                        .await?,
                );
                all_1
            })]),
        )
        .await
    })
}

/// `hermes_cli.kanban_diagnostics:_latest_gave_up_is_terminal_provider`
fn latest_gave_up_is_terminal_provider(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let events = locals.take("events");
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:reversed",
                Args::new([call(world, "builtins:list", Args::new([events.clone()])).await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let ev = thing_2;
            let kind = call(
                world,
                "hermes_cli.kanban_diagnostics:_event_kind",
                Args::new([ev.clone()]),
            )
            .await?;
            if equal(world, &kind, &text("gave_up")).await? {
                return call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &call(
                                world,
                                "hermes_cli.kanban_diagnostics:_parse_payload",
                                Args::new([ev.clone()]),
                            )
                            .await?,
                            "get",
                            Args::new([text("terminal_provider")]),
                        )
                        .await?]),
                )
                .await;
            }
            if contains(
                world,
                &set(
                    world,
                    vec![
                        text("unblocked"),
                        text("promoted"),
                        text("completed"),
                        text("claimed"),
                    ],
                )
                .await?,
                &kind,
            )
            .await?
            {
                return Ok(Val::Bool(false));
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.kanban_diagnostics:_cli_hint`
fn cli_hint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let label = locals.take("label");
        let command = locals.take("command");
        let suggested = locals.take("suggested");
        call(
            world,
            "hermes_cli.kanban_diagnostics:DiagnosticAction",
            Args::default()
                .with("kind", text("cli_hint"))
                .with("label", label.clone())
                .with("payload", {
                    let new_1 = NewDict::default();
                    new_1.put(text("command"), command.clone());
                    new_1.done()
                })
                .with("suggested", suggested.clone()),
        )
        .await
    })
}

/// `hermes_cli.kanban_diagnostics:_log_hint_action`
fn log_hint_action(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task_id = locals.take("task_id");
        let cmd = {
            let mut shown_1 = String::new();
            shown_1.push_str("hermes kanban log ");
            shown_1 += &shown(world, &task_id, ' ', "").await?;
            Val::from(shown_1)
        };
        call(
            world,
            "hermes_cli.kanban_diagnostics:_cli_hint",
            Args::new([
                {
                    let mut shown_2 = String::new();
                    shown_2.push_str("Check logs: ");
                    shown_2 += &shown(world, &cmd, ' ', "").await?;
                    Val::from(shown_2)
                },
                cmd.clone(),
            ])
            .with("suggested", Val::Bool(true)),
        )
        .await
    })
}

/// `hermes_cli.kanban_diagnostics:_error_snippet`
fn error_snippet(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let last_err = locals.take("last_err");
        let err_text = if world.is_true(&last_err).await? {
            world
                .call(
                    &{
                        let first_1 = last_err.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    },
                    "strip",
                    Args::default(),
                )
                .await?
        } else {
            text("")
        };
        Ok(if world.is_true(&err_text).await? {
            op(
                world,
                Op::Add,
                &item(
                    world,
                    &err_text,
                    &slice(world, Val::None, Val::Int(500), Val::None).await?,
                )
                .await?,
                &if ordered(
                    world,
                    &call(world, "builtins:len", Args::new([err_text.clone()])).await?,
                    &Val::Int(500),
                    std::cmp::Ordering::is_gt,
                )
                .await?
                {
                    text("…")
                } else {
                    text("")
                },
            )
            .await?
        } else {
            text("")
        })
    })
}

/// `hermes_cli.kanban_diagnostics:_active_hallucination_events`
fn active_hallucination_events(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let events = locals.take("events");
        let kind = locals.take("kind");
        let active = list(vec![]);
        let mut each_1 = Each::of(world, &events).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let ev = thing_2;
            let k = call(
                world,
                "hermes_cli.kanban_diagnostics:_event_kind",
                Args::new([ev.clone()]),
            )
            .await?;
            if contains(
                world,
                &set(world, vec![text("completed"), text("edited")]).await?,
                &k,
            )
            .await?
            {
                world.call(&active, "clear", Args::default()).await?;
            } else if equal(world, &k, &kind).await? {
                world
                    .call(&active, "append", Args::new([ev.clone()]))
                    .await?;
            }
        }
        Ok(active.clone())
    })
}

/// `hermes_cli.kanban_diagnostics:_unique_payload_ids`
fn unique_payload_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hits = locals.take("hits");
        let key = locals.take("key");
        let out = list(vec![]);
        let mut pid = Val::None;
        let mut each_1 = Each::of(world, &hits).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let ev = thing_2;
            let mut each_3 = Each::of(world, &{
                let first_5 = world
                    .call(
                        &call(
                            world,
                            "hermes_cli.kanban_diagnostics:_parse_payload",
                            Args::new([ev.clone()]),
                        )
                        .await?,
                        "get",
                        Args::new([key.clone(), list(vec![])]),
                    )
                    .await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    list(vec![])
                }
            })
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                pid = thing_4;
                if !contains(world, &out, &pid).await? {
                    world.call(&out, "append", Args::new([pid.clone()])).await?;
                }
            }
        }
        Ok(out.clone())
    })
}

/// `hermes_cli.kanban_diagnostics:_generic_recovery_actions`
fn generic_recovery_actions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let running = locals.take("running");
        let out = list(vec![]);
        if world.is_true(&running).await? {
            world
                .call(
                    &out,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.kanban_diagnostics:DiagnosticAction",
                        Args::default()
                            .with("kind", text("reclaim"))
                            .with("label", text("Reclaim task"))
                            .with("payload", NewDict::default().done()),
                    )
                    .await?]),
                )
                .await?;
        }
        world
            .call(
                &out,
                "append",
                Args::new([call(
                    world,
                    "hermes_cli.kanban_diagnostics:DiagnosticAction",
                    Args::default()
                        .with("kind", text("reassign"))
                        .with("label", text("Reassign to different profile"))
                        .with("payload", {
                            let new_1 = NewDict::default();
                            new_1.put(text("reclaim_first"), running.clone());
                            new_1.done()
                        }),
                )
                .await?]),
            )
            .await?;
        Ok(out.clone())
    })
}

/// `hermes_cli.kanban_diagnostics:_is_running`
fn is_running(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        Ok(Val::Bool(
            equal(
                world,
                &call(
                    world,
                    "hermes_cli.kanban_diagnostics:_task_field",
                    Args::new([task.clone(), text("status")]),
                )
                .await?,
                &text("running"),
            )
            .await?,
        ))
    })
}

/// `hermes_cli.kanban_diagnostics:_runs_newest_first`
fn runs_newest_first(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let runs = locals.take("runs");
        call(
            world,
            "builtins:list",
            Args::new([call(
                world,
                "builtins:reversed",
                Args::new([call(
                    world,
                    "builtins:sorted",
                    Args::new([runs.clone()]).with(
                        "key",
                        world.closure(
                            "hermes_cli.kanban_diagnostics:_runs_newest_first.<locals>.<lambda>",
                            &[],
                            runs_newest_first_lambda,
                            vec![Param {
                                name: "r",
                                kind: "",
                                default: None,
                            }],
                            &[],
                        ),
                    ),
                )
                .await?]),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.kanban_diagnostics:_runs_newest_first.<locals>.<lambda>`
fn runs_newest_first_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let r = locals.take("r");
        Ok(call(
            world,
            "hermes_cli.kanban_diagnostics:_task_field",
            Args::new([r.clone(), text("id"), Val::Int(0)]),
        )
        .await?)
    })
}

/// `hermes_cli.kanban_diagnostics:_aux_slot_explicit`
fn aux_slot_explicit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slot = locals.take("slot");
        if !(world
            .is_instance(&slot, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let provider = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = world
                                    .call(&slot, "get", Args::new([text("provider")]))
                                    .await?;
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
        if world.is_true(&provider).await? && (!equal(world, &provider, &text("auto")).await?) {
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool({
            let mut found_2 = false;
            let mut each_4 = Each::of(
                world,
                &Val::tuple([text("model"), text("base_url"), text("api_key")]),
            )
            .await?;
            'search_3: while let Some(thing_5) = each_4.next(world).await? {
                let key = thing_5;
                if world
                    .is_true(
                        &world
                            .call(
                                &call(
                                    world,
                                    "builtins:str",
                                    Args::new([{
                                        let first_6 = world
                                            .call(&slot, "get", Args::new([key.clone()]))
                                            .await?;
                                        if world.is_true(&first_6).await? {
                                            first_6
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
                    )
                    .await?
                {
                    found_2 = true;
                    break 'search_3;
                }
            }
            found_2
        }))
    })
}

/// `hermes_cli.kanban_diagnostics:_main_model_visible`
fn main_model_visible(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw_config = locals.take("raw_config");
        if !(world
            .is_instance(&raw_config, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let model_cfg = world
            .call(&raw_config, "get", Args::new([text("model")]))
            .await?;
        if world
            .is_instance(&model_cfg, &world.name("builtins:dict")?)
            .await?
        {
            let provider = world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_1 = world
                                .call(&model_cfg, "get", Args::new([text("provider")]))
                                .await?;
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
            let model = world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_4 = world
                                .call(&model_cfg, "get", Args::new([text("default")]))
                                .await?;
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                {
                                    let first_3 = world
                                        .call(&model_cfg, "get", Args::new([text("model")]))
                                        .await?;
                                    if world.is_true(&first_3).await? {
                                        first_3
                                    } else {
                                        {
                                            let first_2 = world
                                                .call(&model_cfg, "get", Args::new([text("name")]))
                                                .await?;
                                            if world.is_true(&first_2).await? {
                                                first_2
                                            } else {
                                                text("")
                                            }
                                        }
                                    }
                                }
                            }
                        }]),
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            return call(
                world,
                "builtins:bool",
                Args::new([{
                    let first_5 = provider.clone();
                    if world.is_true(&first_5).await? {
                        model.clone()
                    } else {
                        first_5
                    }
                }]),
            )
            .await;
        }
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_6 = model_cfg.clone();
                            if world.is_true(&first_6).await? {
                                first_6
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?]),
        )
        .await
    })
}

/// `hermes_cli.kanban_diagnostics:triage_aux_status`
fn triage_aux_status(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        if !(world
            .is_instance(&config, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let explicit = world
            .call(&config, "get", Args::new([text("triage_aux_status")]))
            .await?;
        if world
            .is_instance(&explicit, &world.name("builtins:dict")?)
            .await?
        {
            return Ok(explicit.clone());
        }
        let mut aux = world
            .call(&config, "get", Args::new([text("auxiliary")]))
            .await?;
        let kanban_cfg = if world
            .is_instance(
                &world
                    .call(&config, "get", Args::new([text("kanban")]))
                    .await?,
                &world.name("builtins:dict")?,
            )
            .await?
        {
            world
                .call(&config, "get", Args::new([text("kanban")]))
                .await?
        } else {
            NewDict::default().done()
        };
        if !(world
            .is_instance(&aux, &world.name("builtins:dict")?)
            .await?)
            && !world.is_true(&kanban_cfg).await?
            && (!contains(world, &config, &text("model")).await?)
        {
            return Ok(Val::None);
        }
        aux = if world
            .is_instance(&aux, &world.name("builtins:dict")?)
            .await?
        {
            aux.clone()
        } else {
            NewDict::default().done()
        };
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("auto_decompose"),
                if world
                    .is_instance(&kanban_cfg, &world.name("builtins:dict")?)
                    .await?
                    && (contains(world, &kanban_cfg, &text("auto_decompose")).await?)
                {
                    call(
                        world,
                        "builtins:bool",
                        Args::new([item(world, &kanban_cfg, &text("auto_decompose")).await?]),
                    )
                    .await?
                } else {
                    Val::Bool(true)
                },
            );
            new_1.put(
                text("decomposer_explicit"),
                call(
                    world,
                    "hermes_cli.kanban_diagnostics:_aux_slot_explicit",
                    Args::new([world
                        .call(&aux, "get", Args::new([text("kanban_decomposer")]))
                        .await?]),
                )
                .await?,
            );
            new_1.put(
                text("specifier_explicit"),
                call(
                    world,
                    "hermes_cli.kanban_diagnostics:_aux_slot_explicit",
                    Args::new([world
                        .call(&aux, "get", Args::new([text("triage_specifier")]))
                        .await?]),
                )
                .await?,
            );
            new_1.put(
                text("main_model_visible"),
                call(
                    world,
                    "hermes_cli.kanban_diagnostics:_main_model_visible",
                    Args::new([config.clone()]),
                )
                .await?,
            );
            new_1.done()
        })
    })
}

/// `hermes_cli.kanban_diagnostics:_positive_int`
fn positive_int(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let default = locals.take("default");
        let mut parsed = Val::None;
        let mut done_1 = block(async {
            parsed = call(world, "builtins:int", Args::new([value.clone()])).await?;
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
                    return Ok(Flow::Return(default.clone()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(
            if ordered(world, &parsed, &Val::Int(1), std::cmp::Ordering::is_ge).await? {
                parsed.clone()
            } else {
                default.clone()
            },
        )
    })
}

/// `hermes_cli.kanban_diagnostics:_rule_hallucinated_cards`
fn rule_hallucinated_cards(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let events = locals.take("events");
        let hits = call(
            world,
            "hermes_cli.kanban_diagnostics:_active_hallucination_events",
            Args::new([events.clone(), text("completion_blocked_hallucination")]),
        )
        .await?;
        if !world.is_true(&hits).await? {
            return Ok(list(vec![]));
        }
        let mut actions = list(vec![
            call(
                world,
                "hermes_cli.kanban_diagnostics:DiagnosticAction",
                Args::default()
                    .with("kind", text("comment"))
                    .with("label", text("Add a comment explaining what to do"))
                    .with("suggested", Val::Bool(false)),
            )
            .await?,
        ]);
        actions = change(
            world,
            Op::Add,
            &actions,
            &call(
                world,
                "hermes_cli.kanban_diagnostics:_generic_recovery_actions",
                Args::new([task.clone()]).with(
                    "running",
                    call(
                        world,
                        "hermes_cli.kanban_diagnostics:_is_running",
                        Args::new([task.clone()]),
                    )
                    .await?,
                ),
            )
            .await?,
        )
        .await?;
        Ok(list(vec![call(world, "hermes_cli.kanban_diagnostics:Diagnostic", Args::default().with("kind", text("hallucinated_cards")).with("severity", text("error")).with("title", text("Worker claimed cards that don't exist")).with("detail", text("The completing worker declared created_cards that either didn't exist or weren't created by its profile. The completion was blocked and the task stayed in its prior state. Usually means the worker hallucinated ids instead of capturing return values from kanban_create.")).with("actions", actions.clone()).with("first_seen_at", call(world, "hermes_cli.kanban_diagnostics:_event_ts", Args::new([item(world, &hits, &Val::Int(0)).await?])).await?).with("last_seen_at", call(world, "hermes_cli.kanban_diagnostics:_event_ts", Args::new([item(world, &hits, &Val::Int(-1)).await?])).await?).with("count", call(world, "builtins:len", Args::new([hits.clone()])).await?).with("data", { let new_1 = NewDict::default();
new_1.put(text("phantom_ids"), call(world, "hermes_cli.kanban_diagnostics:_unique_payload_ids", Args::new([hits.clone(), text("phantom_cards")])).await?);
new_1.done() })).await?]))
    })
}

/// `hermes_cli.kanban_diagnostics:_rule_triage_aux_unavailable`
fn rule_triage_aux_unavailable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let now = locals.take("now");
        let cfg = locals.take("cfg");
        if !equal(
            world,
            &call(
                world,
                "hermes_cli.kanban_diagnostics:_task_field",
                Args::new([task.clone(), text("status")]),
            )
            .await?,
            &text("triage"),
        )
        .await?
        {
            return Ok(list(vec![]));
        }
        let status = call(
            world,
            "hermes_cli.kanban_diagnostics:triage_aux_status",
            Args::new([cfg.clone()]),
        )
        .await?;
        if status.is_none() {
            return Ok(list(vec![]));
        }
        let auto_decompose = call(
            world,
            "builtins:bool",
            Args::new([world
                .call(&status, "get", Args::new([text("auto_decompose")]))
                .await?]),
        )
        .await?;
        let main_visible = call(
            world,
            "builtins:bool",
            Args::new([world
                .call(&status, "get", Args::new([text("main_model_visible")]))
                .await?]),
        )
        .await?;
        let decomposer_explicit = call(
            world,
            "builtins:bool",
            Args::new([world
                .call(&status, "get", Args::new([text("decomposer_explicit")]))
                .await?]),
        )
        .await?;
        let specifier_explicit = call(
            world,
            "builtins:bool",
            Args::new([world
                .call(&status, "get", Args::new([text("specifier_explicit")]))
                .await?]),
        )
        .await?;
        let [part_1, part_2, part_3, part_4] = unpack(
            world,
            &item(
                world,
                &world
                    .look_up("hermes_cli.kanban_diagnostics:_TRIAGE_SLOTS")
                    .await?,
                &auto_decompose,
            )
            .await?,
        )
        .await?;
        let primary_slot = part_1;
        let fallback_slot = part_2;
        let primary_desc = part_3;
        let detail_path = part_4;
        let [part_5, part_6] = unpack(
            world,
            &if world.is_true(&auto_decompose).await? {
                Val::tuple([decomposer_explicit.clone(), specifier_explicit.clone()])
            } else {
                Val::tuple([specifier_explicit.clone(), decomposer_explicit.clone()])
            },
        )
        .await?;
        let primary_explicit = part_5;
        let fallback_explicit = part_6;
        if world.is_true(&primary_explicit).await? || world.is_true(&main_visible).await? {
            return Ok(list(vec![]));
        }
        let task_id = {
            let first_7 = call(
                world,
                "hermes_cli.kanban_diagnostics:_task_field",
                Args::new([task.clone(), text("id")]),
            )
            .await?;
            if world.is_true(&first_7).await? {
                first_7
            } else {
                text("<task_id>")
            }
        };
        let actions = list(vec![
            call(
                world,
                "hermes_cli.kanban_diagnostics:_cli_hint",
                Args::new([
                    {
                        let mut shown_8 = String::new();
                        shown_8.push_str("Configure ");
                        shown_8 += &shown(world, &primary_slot, ' ', "").await?;
                        Val::from(shown_8)
                    },
                    {
                        let mut shown_9 = String::new();
                        shown_9.push_str("hermes config set ");
                        shown_9 += &shown(world, &primary_slot, ' ', "").await?;
                        shown_9.push_str(".provider auto");
                        Val::from(shown_9)
                    },
                ])
                .with("suggested", Val::Bool(true)),
            )
            .await?,
        ]);
        if !world.is_true(&fallback_explicit).await? && !world.is_true(&main_visible).await? {
            world
                .call(
                    &actions,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.kanban_diagnostics:_cli_hint",
                        Args::new([
                            {
                                let mut shown_10 = String::new();
                                shown_10.push_str("Or configure fallback ");
                                shown_10 += &shown(world, &fallback_slot, ' ', "").await?;
                                Val::from(shown_10)
                            },
                            {
                                let mut shown_11 = String::new();
                                shown_11.push_str("hermes config set ");
                                shown_11 += &shown(world, &fallback_slot, ' ', "").await?;
                                shown_11.push_str(".provider auto");
                                Val::from(shown_11)
                            },
                        ]),
                    )
                    .await?]),
                )
                .await?;
        }
        if !world.is_true(&auto_decompose).await? {
            let cmd = {
                let mut shown_12 = String::new();
                shown_12.push_str("hermes kanban specify ");
                shown_12 += &shown(world, &task_id, ' ', "").await?;
                Val::from(shown_12)
            };
            world
                .call(
                    &actions,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.kanban_diagnostics:_cli_hint",
                        Args::new([
                            {
                                let mut shown_13 = String::new();
                                shown_13.push_str("Specify manually: ");
                                shown_13 += &shown(world, &cmd, ' ', "").await?;
                                Val::from(shown_13)
                            },
                            cmd.clone(),
                        ]),
                    )
                    .await?]),
                )
                .await?;
        }
        Ok(list(vec![call(world, "hermes_cli.kanban_diagnostics:Diagnostic", Args::default().with("kind", text("triage_aux_unavailable")).with("severity", text("warning")).with("title", { let mut shown_14 = String::new();
shown_14.push_str("Triage ");
shown_14 += &shown(world, &primary_desc, ' ', "").await?;
shown_14.push_str(" has no usable model");
Val::from(shown_14) }).with("detail", { let mut shown_15 = String::new();
shown_15.push_str("This task is still in triage and no working auxiliary model is visible to the dispatcher. ");
shown_15 += &shown(world, &detail_path, ' ', "").await?;
shown_15.push_str(" The default slot uses `provider: auto` which falls back to the main model, but no main model is configured either. Configure the slot directly or set a main model so the auto fallback can take over.");
Val::from(shown_15) }).with("actions", actions.clone()).with("first_seen_at", now.clone()).with("last_seen_at", now.clone()).with("count", Val::Int(1)).with("data", { let new_16 = NewDict::default();
new_16.put(text("task_id"), task_id.clone());
new_16.put(text("auto_decompose"), auto_decompose.clone());
new_16.put(text("primary_slot"), primary_slot.clone());
new_16.put(text("main_model_visible"), main_visible.clone());
new_16.done() })).await?]))
    })
}

/// `hermes_cli.kanban_diagnostics:_rule_prose_phantom_refs`
fn rule_prose_phantom_refs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let events = locals.take("events");
        let hits = call(
            world,
            "hermes_cli.kanban_diagnostics:_active_hallucination_events",
            Args::new([events.clone(), text("suspected_hallucinated_references")]),
        )
        .await?;
        if !world.is_true(&hits).await? {
            return Ok(list(vec![]));
        }
        Ok(list(vec![call(world, "hermes_cli.kanban_diagnostics:Diagnostic", Args::default().with("kind", text("prose_phantom_refs")).with("severity", text("warning")).with("title", text("Completion summary references unknown task ids")).with("detail", text("The completion summary mentions task ids that don't resolve in this board's database. The completion itself succeeded, but downstream consumers parsing the summary may be pointed at cards that never existed.")).with("actions", call(world, "hermes_cli.kanban_diagnostics:_generic_recovery_actions", Args::new([task.clone()]).with("running", call(world, "hermes_cli.kanban_diagnostics:_is_running", Args::new([task.clone()])).await?)).await?).with("first_seen_at", call(world, "hermes_cli.kanban_diagnostics:_event_ts", Args::new([item(world, &hits, &Val::Int(0)).await?])).await?).with("last_seen_at", call(world, "hermes_cli.kanban_diagnostics:_event_ts", Args::new([item(world, &hits, &Val::Int(-1)).await?])).await?).with("count", call(world, "builtins:len", Args::new([hits.clone()])).await?).with("data", { let new_1 = NewDict::default();
new_1.put(text("phantom_refs"), call(world, "hermes_cli.kanban_diagnostics:_unique_payload_ids", Args::new([hits.clone(), text("phantom_refs")])).await?);
new_1.done() })).await?]))
    })
}

/// `hermes_cli.kanban_diagnostics:_failure_threshold`
fn failure_threshold(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cfg = locals.take("cfg");
        world
            .call(
                &cfg,
                "get",
                Args::new([
                    text("failure_threshold"),
                    world
                        .call(
                            &cfg,
                            "get",
                            Args::new([text("spawn_failure_threshold"), Val::Int(3)]),
                        )
                        .await?,
                ]),
            )
            .await
    })
}

/// `hermes_cli.kanban_diagnostics:_rule_repeated_failures`
fn rule_repeated_failures(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let events = locals.take("events");
        let runs = locals.take("runs");
        let now = locals.take("now");
        let cfg = locals.take("cfg");
        if contains(
            world,
            &Val::tuple([text("done"), text("archived"), text("running")]),
            &call(
                world,
                "hermes_cli.kanban_diagnostics:_task_field",
                Args::new([task.clone(), text("status")]),
            )
            .await?,
        )
        .await?
        {
            return Ok(list(vec![]));
        }
        let threshold = call(
            world,
            "hermes_cli.kanban_diagnostics:_positive_int",
            Args::new([
                call(
                    world,
                    "hermes_cli.kanban_diagnostics:_failure_threshold",
                    Args::new([cfg.clone()]),
                )
                .await?,
                Val::Int(3),
            ]),
        )
        .await?;
        let failure_limit = call(
            world,
            "hermes_cli.kanban_diagnostics:_positive_int",
            Args::new([
                world
                    .call(&cfg, "get", Args::new([text("failure_limit")]))
                    .await?,
                threshold.clone(),
            ]),
        )
        .await?;
        let mut failures = call(
            world,
            "hermes_cli.kanban_diagnostics:_first_field",
            Args::new([
                task.clone(),
                text("consecutive_failures"),
                text("spawn_failures"),
                Val::Int(0),
            ]),
        )
        .await?;
        let terminal_trip = call(
            world,
            "hermes_cli.kanban_diagnostics:_latest_gave_up_is_terminal_provider",
            Args::new([events.clone()]),
        )
        .await?;
        if !world.is_true(&terminal_trip).await?
            && (failures.is_none()
                || (ordered(world, &failures, &threshold, std::cmp::Ordering::is_lt).await?))
        {
            return Ok(list(vec![]));
        }
        failures = {
            let first_1 = failures.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Int(0)
            }
        };
        let last_err = call(
            world,
            "hermes_cli.kanban_diagnostics:_first_field",
            Args::new([
                task.clone(),
                text("last_failure_error"),
                text("last_spawn_error"),
            ]),
        )
        .await?;
        let assignee = call(
            world,
            "hermes_cli.kanban_diagnostics:_task_field",
            Args::new([task.clone(), text("assignee")]),
        )
        .await?;
        let most_recent_outcome = {
            let mut found_2 = None;
            let mut each_4 = Each::of(
                world,
                &world
                    .iterator(&list({
                        let mut all_6 = Vec::new();
                        let mut each_7 = Each::of(
                            world,
                            &call(
                                world,
                                "hermes_cli.kanban_diagnostics:_runs_newest_first",
                                Args::new([runs.clone()]),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_8) = each_7.next(world).await? {
                            let r = thing_8;
                            all_6.push(
                                call(
                                    world,
                                    "hermes_cli.kanban_diagnostics:_task_field",
                                    Args::new([r.clone(), text("outcome")]),
                                )
                                .await?,
                            );
                        }
                        all_6
                    }))
                    .await?,
            )
            .await?;
            'search_3: while let Some(thing_5) = each_4.next(world).await? {
                let oc = thing_5;
                if !(contains(
                    world,
                    &set(
                        world,
                        vec![text("spawn_failed"), text("timed_out"), text("crashed")],
                    )
                    .await?,
                    &oc,
                )
                .await?)
                {
                    continue;
                }
                found_2 = Some(oc.clone());
                break 'search_3;
            }
            match found_2 {
                Some(found_2) => found_2,
                None => Val::None,
            }
        };
        let actions = list(vec![]);
        if (equal(world, &most_recent_outcome, &text("spawn_failed")).await?)
            && world.is_true(&assignee).await?
            && (!equal(world, &assignee, &text("default")).await?)
        {
            let [part_11, part_12] = unpack(
                world,
                &Val::tuple([
                    {
                        let mut shown_9 = String::new();
                        shown_9.push_str("hermes -p ");
                        shown_9 += &shown(world, &assignee, ' ', "").await?;
                        shown_9.push_str(" doctor");
                        Val::from(shown_9)
                    },
                    {
                        let mut shown_10 = String::new();
                        shown_10.push_str("hermes -p ");
                        shown_10 += &shown(world, &assignee, ' ', "").await?;
                        shown_10.push_str(" auth");
                        Val::from(shown_10)
                    },
                ]),
            )
            .await?;
            let doctor = part_11;
            let auth = part_12;
            world
                .call(
                    &actions,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.kanban_diagnostics:_cli_hint",
                        Args::new([
                            {
                                let mut shown_13 = String::new();
                                shown_13.push_str("Verify profile: ");
                                shown_13 += &shown(world, &doctor, ' ', "").await?;
                                Val::from(shown_13)
                            },
                            doctor.clone(),
                        ])
                        .with("suggested", Val::Bool(true)),
                    )
                    .await?]),
                )
                .await?;
            world
                .call(
                    &actions,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.kanban_diagnostics:_cli_hint",
                        Args::new([
                            {
                                let mut shown_14 = String::new();
                                shown_14.push_str("Fix profile auth: ");
                                shown_14 += &shown(world, &auth, ' ', "").await?;
                                Val::from(shown_14)
                            },
                            auth.clone(),
                        ]),
                    )
                    .await?]),
                )
                .await?;
        } else if contains(
            world,
            &set(world, vec![text("timed_out"), text("crashed")]).await?,
            &most_recent_outcome,
        )
        .await?
        {
            let task_id = call(
                world,
                "hermes_cli.kanban_diagnostics:_task_field",
                Args::new([task.clone(), text("id")]),
            )
            .await?;
            if world.is_true(&task_id).await? {
                world
                    .call(
                        &actions,
                        "append",
                        Args::new([call(
                            world,
                            "hermes_cli.kanban_diagnostics:_log_hint_action",
                            Args::new([task_id.clone()]),
                        )
                        .await?]),
                    )
                    .await?;
            }
        }
        world
            .call(
                &actions,
                "extend",
                Args::new([call(
                    world,
                    "hermes_cli.kanban_diagnostics:_generic_recovery_actions",
                    Args::new([task.clone()]).with(
                        "running",
                        call(
                            world,
                            "hermes_cli.kanban_diagnostics:_is_running",
                            Args::new([task.clone()]),
                        )
                        .await?,
                    ),
                )
                .await?]),
            )
            .await?;
        let severity = if ordered(
            world,
            &failures,
            &op(world, Op::Mul, &threshold, &Val::Int(2)).await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            text("critical")
        } else {
            text("error")
        };
        let err_snippet = call(
            world,
            "hermes_cli.kanban_diagnostics:_error_snippet",
            Args::new([last_err.clone()]),
        )
        .await?;
        let outcome_label = world
            .call(
                &world
                    .look_up("hermes_cli.kanban_diagnostics:_OUTCOME_LABELS")
                    .await?,
                "get",
                Args::new([
                    {
                        let first_15 = most_recent_outcome.clone();
                        if world.is_true(&first_15).await? {
                            first_15
                        } else {
                            text("")
                        }
                    },
                    text("failure"),
                ]),
            )
            .await?;
        let mut title = Val::None;
        let mut detail = Val::None;
        if world.is_true(&terminal_trip).await? {
            title = text(
                "Provider rejected this profile's credential or model — blocked after one attempt",
            );
            detail = {
                let mut shown_16 = String::new();
                shown_16.push_str("The worker's provider call failed with an error a retry cannot fix (revoked or invalid API key, model not found), so the dispatcher blocked the task instead of spending the ");
                shown_16 += &shown(world, &failure_limit, ' ', "").await?;
                shown_16.push_str("-attempt retry budget on it. Full last error:\n\n");
                shown_16 += &shown(world, &err_snippet, ' ', "").await?;
                shown_16.push_str("\n\nFix the assignee profile's provider credentials/model, then unblock the task.");
                Val::from(shown_16)
            };
        } else if world.is_true(&err_snippet).await? {
            title = {
                let mut shown_17 = String::new();
                shown_17.push_str("Agent ");
                shown_17 += &shown(world, &outcome_label, ' ', "").await?;
                shown_17.push_str(" x");
                shown_17 += &shown(world, &failures, ' ', "").await?;
                shown_17.push_str(": ");
                shown_17 += &shown(
                    world,
                    &item(
                        world,
                        &item(
                            world,
                            &world
                                .call(&err_snippet, "splitlines", Args::default())
                                .await?,
                            &Val::Int(0),
                        )
                        .await?,
                        &slice(world, Val::None, Val::Int(160), Val::None).await?,
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_17)
            };
            detail = {
                let mut shown_18 = String::new();
                shown_18.push_str("This task has failed ");
                shown_18 += &shown(world, &failures, ' ', "").await?;
                shown_18.push_str(" times in a row (most recent: ");
                shown_18 += &shown(world, &outcome_label, ' ', "").await?;
                shown_18.push_str("). Full last error:\n\n");
                shown_18 += &shown(world, &err_snippet, ' ', "").await?;
                shown_18.push_str("\n\nThe dispatcher circuit breaker is configured for ");
                shown_18 += &shown(world, &failure_limit, ' ', "").await?;
                shown_18.push_str(" consecutive non-success attempts. Fix the root cause and reclaim or unblock the task to retry.");
                Val::from(shown_18)
            };
        } else {
            title = {
                let mut shown_19 = String::new();
                shown_19.push_str("Agent ");
                shown_19 += &shown(world, &outcome_label, ' ', "").await?;
                shown_19.push_str(" x");
                shown_19 += &shown(world, &failures, ' ', "").await?;
                shown_19.push_str(" (no error recorded)");
                Val::from(shown_19)
            };
            detail = {
                let mut shown_20 = String::new();
                shown_20.push_str("This task has failed ");
                shown_20 += &shown(world, &failures, ' ', "").await?;
                shown_20.push_str(" times in a row (most recent: ");
                shown_20 += &shown(world, &outcome_label, ' ', "").await?;
                shown_20.push_str(") but no error text was captured. Check the suggested command or the worker log.");
                Val::from(shown_20)
            };
        }
        Ok(list(vec![
            call(
                world,
                "hermes_cli.kanban_diagnostics:Diagnostic",
                Args::default()
                    .with("kind", text("repeated_failures"))
                    .with("severity", severity.clone())
                    .with("title", title.clone())
                    .with("detail", detail.clone())
                    .with("actions", actions.clone())
                    .with("first_seen_at", now.clone())
                    .with("last_seen_at", now.clone())
                    .with("count", failures.clone())
                    .with("data", {
                        let new_21 = NewDict::default();
                        new_21.put(text("consecutive_failures"), failures.clone());
                        new_21.put(text("most_recent_outcome"), most_recent_outcome.clone());
                        new_21.put(text("last_error"), last_err.clone());
                        new_21.put(text("failure_threshold"), threshold.clone());
                        new_21.put(text("failure_limit"), failure_limit.clone());
                        new_21.done()
                    }),
            )
            .await?,
        ]))
    })
}

/// `hermes_cli.kanban_diagnostics:_rule_repeated_crashes`
fn rule_repeated_crashes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let runs = locals.take("runs");
        let now = locals.take("now");
        let cfg = locals.take("cfg");
        if contains(
            world,
            &Val::tuple([text("done"), text("archived"), text("running")]),
            &call(
                world,
                "hermes_cli.kanban_diagnostics:_task_field",
                Args::new([task.clone(), text("status")]),
            )
            .await?,
        )
        .await?
        {
            return Ok(list(vec![]));
        }
        if ordered(
            world,
            &{
                let first_1 = call(
                    world,
                    "hermes_cli.kanban_diagnostics:_task_field",
                    Args::new([task.clone(), text("consecutive_failures"), Val::Int(0)]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::Int(0)
                }
            },
            &call(
                world,
                "builtins:int",
                Args::new([call(
                    world,
                    "hermes_cli.kanban_diagnostics:_failure_threshold",
                    Args::new([cfg.clone()]),
                )
                .await?]),
            )
            .await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            return Ok(list(vec![]));
        }
        let threshold = call(
            world,
            "builtins:int",
            Args::new([world
                .call(
                    &cfg,
                    "get",
                    Args::new([text("crash_threshold"), Val::Int(2)]),
                )
                .await?]),
        )
        .await?;
        let mut consecutive = Val::Int(0);
        let mut last_err = Val::None;
        let mut each_2 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.kanban_diagnostics:_runs_newest_first",
                Args::new([runs.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let r = thing_3;
            let outcome = call(
                world,
                "hermes_cli.kanban_diagnostics:_task_field",
                Args::new([r.clone(), text("outcome")]),
            )
            .await?;
            if equal(world, &outcome, &text("crashed")).await? {
                consecutive = change(world, Op::Add, &consecutive, &Val::Int(1)).await?;
                if last_err.is_none() {
                    last_err = call(
                        world,
                        "hermes_cli.kanban_diagnostics:_task_field",
                        Args::new([r.clone(), text("error")]),
                    )
                    .await?;
                }
            } else if contains(
                world,
                &set(world, vec![text("completed"), text("reclaimed")]).await?,
                &outcome,
            )
            .await?
            {
                break;
            }
        }
        if ordered(world, &consecutive, &threshold, std::cmp::Ordering::is_lt).await? {
            return Ok(list(vec![]));
        }
        let task_id = call(
            world,
            "hermes_cli.kanban_diagnostics:_task_field",
            Args::new([task.clone(), text("id")]),
        )
        .await?;
        let actions = list(vec![]);
        if world.is_true(&task_id).await? {
            world
                .call(
                    &actions,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.kanban_diagnostics:_log_hint_action",
                        Args::new([task_id.clone()]),
                    )
                    .await?]),
                )
                .await?;
        }
        world
            .call(
                &actions,
                "extend",
                Args::new([call(
                    world,
                    "hermes_cli.kanban_diagnostics:_generic_recovery_actions",
                    Args::new([task.clone()]).with(
                        "running",
                        call(
                            world,
                            "hermes_cli.kanban_diagnostics:_is_running",
                            Args::new([task.clone()]),
                        )
                        .await?,
                    ),
                )
                .await?]),
            )
            .await?;
        let severity = if ordered(
            world,
            &consecutive,
            &op(world, Op::Mul, &threshold, &Val::Int(2)).await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            text("critical")
        } else {
            text("error")
        };
        let err_snippet = call(
            world,
            "hermes_cli.kanban_diagnostics:_error_snippet",
            Args::new([last_err.clone()]),
        )
        .await?;
        let mut title = Val::None;
        let mut detail = Val::None;
        if world.is_true(&err_snippet).await? {
            title = {
                let mut shown_4 = String::new();
                shown_4.push_str("Agent crashed ");
                shown_4 += &shown(world, &consecutive, ' ', "").await?;
                shown_4.push_str("x: ");
                shown_4 += &shown(
                    world,
                    &item(
                        world,
                        &item(
                            world,
                            &world
                                .call(&err_snippet, "splitlines", Args::default())
                                .await?,
                            &Val::Int(0),
                        )
                        .await?,
                        &slice(world, Val::None, Val::Int(160), Val::None).await?,
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_4)
            };
            detail = {
                let mut shown_5 = String::new();
                shown_5.push_str("The last ");
                shown_5 += &shown(world, &consecutive, ' ', "").await?;
                shown_5.push_str(" runs ended with outcome=crashed. Full last error:\n\n");
                shown_5 += &shown(world, &err_snippet, ' ', "").await?;
                Val::from(shown_5)
            };
        } else {
            title = {
                let mut shown_6 = String::new();
                shown_6.push_str("Agent crashed ");
                shown_6 += &shown(world, &consecutive, ' ', "").await?;
                shown_6.push_str("x (no error recorded)");
                Val::from(shown_6)
            };
            detail = {
                let mut shown_7 = String::new();
                shown_7.push_str("The last ");
                shown_7 += &shown(world, &consecutive, ' ', "").await?;
                shown_7.push_str(" runs ended with outcome=crashed but no error text was captured. Check the worker log for more.");
                Val::from(shown_7)
            };
        }
        Ok(list(vec![
            call(
                world,
                "hermes_cli.kanban_diagnostics:Diagnostic",
                Args::default()
                    .with("kind", text("repeated_crashes"))
                    .with("severity", severity.clone())
                    .with("title", title.clone())
                    .with("detail", detail.clone())
                    .with("actions", actions.clone())
                    .with("first_seen_at", now.clone())
                    .with("last_seen_at", now.clone())
                    .with("count", consecutive.clone())
                    .with("data", {
                        let new_8 = NewDict::default();
                        new_8.put(text("consecutive_crashes"), consecutive.clone());
                        new_8.put(text("last_error"), last_err.clone());
                        new_8.done()
                    }),
            )
            .await?,
        ]))
    })
}

/// `hermes_cli.kanban_diagnostics:_rule_review_dependency_deadlock`
fn rule_review_dependency_deadlock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let events = locals.take("events");
        let now = locals.take("now");
        let cfg = locals.take("cfg");
        if !equal(
            world,
            &call(
                world,
                "hermes_cli.kanban_diagnostics:_task_field",
                Args::new([task.clone(), text("status")]),
            )
            .await?,
            &text("blocked"),
        )
        .await?
        {
            return Ok(list(vec![]));
        }
        let latest_block = {
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "builtins:reversed",
                    Args::new([call(world, "builtins:list", Args::new([events.clone()])).await?]),
                )
                .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let ev = thing_4;
                if !(equal(
                    world,
                    &call(
                        world,
                        "hermes_cli.kanban_diagnostics:_event_kind",
                        Args::new([ev.clone()]),
                    )
                    .await?,
                    &text("blocked"),
                )
                .await?)
                {
                    continue;
                }
                found_1 = Some(ev.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        };
        if latest_block.is_none() {
            return Ok(list(vec![]));
        }
        let reason = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_5 = world
                            .call(
                                &call(
                                    world,
                                    "hermes_cli.kanban_diagnostics:_parse_payload",
                                    Args::new([latest_block.clone()]),
                                )
                                .await?,
                                "get",
                                Args::new([text("reason")]),
                            )
                            .await?;
                        if world.is_true(&first_5).await? {
                            first_5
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
        if !(world
            .is_true(
                &world
                    .call(
                        &world.call(&reason, "lower", Args::default()).await?,
                        "startswith",
                        Args::new([text("review-required:")]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(list(vec![]));
        }
        let graph = world.call(&cfg, "get", Args::new([text("_graph")])).await?;
        if !(world
            .is_instance(&graph, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        let waiting_children = list({
            let mut all_6 = Vec::new();
            let mut each_7 = Each::of(world, &{
                let first_9 = world
                    .call(&graph, "get", Args::new([text("children")]))
                    .await?;
                if world.is_true(&first_9).await? {
                    first_9
                } else {
                    list(vec![])
                }
            })
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let child = thing_8;
                if !(world
                    .is_instance(&child, &world.name("builtins:dict")?)
                    .await?
                    && (equal(
                        world,
                        &world
                            .call(&child, "get", Args::new([text("status")]))
                            .await?,
                        &text("todo"),
                    )
                    .await?))
                {
                    continue;
                }
                all_6.push(child.clone());
            }
            all_6
        });
        if !world.is_true(&waiting_children).await? {
            return Ok(list(vec![]));
        }
        let task_id = call(
            world,
            "builtins:str",
            Args::new([{
                let first_10 = call(
                    world,
                    "hermes_cli.kanban_diagnostics:_task_field",
                    Args::new([task.clone(), text("id")]),
                )
                .await?;
                if world.is_true(&first_10).await? {
                    first_10
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        let child_ids = list({
            let mut all_11 = Vec::new();
            let mut each_12 = Each::of(world, &waiting_children).await?;
            while let Some(thing_13) = each_12.next(world).await? {
                let child = thing_13;
                if !(world
                    .is_true(&world.call(&child, "get", Args::new([text("id")])).await?)
                    .await?)
                {
                    continue;
                }
                all_11.push(
                    call(
                        world,
                        "builtins:str",
                        Args::new([world.call(&child, "get", Args::new([text("id")])).await?]),
                    )
                    .await?,
                );
            }
            all_11
        });
        let actions = list(vec![]);
        if world.is_true(&task_id).await? {
            world
                .call(
                    &actions,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.kanban_diagnostics:_cli_hint",
                        Args::new([text("Complete the finished implementation phase"), {
                            let mut shown_14 = String::new();
                            shown_14.push_str("hermes kanban complete ");
                            shown_14 += &shown(world, &task_id, ' ', "").await?;
                            Val::from(shown_14)
                        }])
                        .with("suggested", Val::Bool(true)),
                    )
                    .await?]),
                )
                .await?;
        }
        if world.is_true(&task_id).await? && world.is_true(&child_ids).await? {
            world
                .call(
                    &actions,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.kanban_diagnostics:_cli_hint",
                        Args::new([text("Or unlink the incorrectly gated reviewer"), {
                            let mut shown_15 = String::new();
                            shown_15.push_str("hermes kanban unlink ");
                            shown_15 += &shown(world, &task_id, ' ', "").await?;
                            shown_15.push_str(" ");
                            shown_15 += &shown(
                                world,
                                &item(world, &child_ids, &Val::Int(0)).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_15)
                        }]),
                    )
                    .await?]),
                )
                .await?;
        }
        let blocked_at = {
            let first_16 = call(
                world,
                "hermes_cli.kanban_diagnostics:_event_ts",
                Args::new([latest_block.clone()]),
            )
            .await?;
            if world.is_true(&first_16).await? {
                first_16
            } else {
                now.clone()
            }
        };
        Ok(list(vec![call(world, "hermes_cli.kanban_diagnostics:Diagnostic", Args::default().with("kind", text("review_dependency_deadlock")).with("severity", text("error")).with("title", { let mut shown_17 = String::new();
shown_17.push_str("Review handoff blocks ");
shown_17 += &shown(world, &call(world, "builtins:len", Args::new([child_ids.clone()])).await?, ' ', "").await?;
shown_17.push_str(" dependent task(s)");
Val::from(shown_17) }).with("detail", text("This implementation is sticky-blocked for review while its downstream task(s) require the implementation to be done or archived before they can run. Complete the finished phase, unlink the incorrect dependency, or migrate this workflow to the first-class review lifecycle.")).with("actions", actions.clone()).with("first_seen_at", blocked_at.clone()).with("last_seen_at", blocked_at.clone()).with("count", call(world, "builtins:len", Args::new([child_ids.clone()])).await?).with("data", { let new_18 = NewDict::default();
new_18.put(text("blocked_parent_id"), task_id.clone());
new_18.put(text("waiting_child_ids"), child_ids.clone());
new_18.put(text("block_reason"), reason.clone());
new_18.done() })).await?]))
    })
}

/// `hermes_cli.kanban_diagnostics:_rule_running_with_open_parents`
fn rule_running_with_open_parents(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let now = locals.take("now");
        let cfg = locals.take("cfg");
        if !equal(
            world,
            &call(
                world,
                "hermes_cli.kanban_diagnostics:_task_field",
                Args::new([task.clone(), text("status")]),
            )
            .await?,
            &text("running"),
        )
        .await?
        {
            return Ok(list(vec![]));
        }
        let graph = world.call(&cfg, "get", Args::new([text("_graph")])).await?;
        if !(world
            .is_instance(&graph, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        let open_parents = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &{
                let first_4 = world
                    .call(&graph, "get", Args::new([text("parents")]))
                    .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    list(vec![])
                }
            })
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let parent = thing_3;
                if !(world
                    .is_instance(&parent, &world.name("builtins:dict")?)
                    .await?
                    && world
                        .is_true(&world.call(&parent, "get", Args::new([text("id")])).await?)
                        .await?
                    && (!contains(
                        world,
                        &Val::tuple([text("done"), text("archived")]),
                        &world
                            .call(&parent, "get", Args::new([text("status")]))
                            .await?,
                    )
                    .await?))
                {
                    continue;
                }
                all_1.push(parent.clone());
            }
            all_1
        });
        if !world.is_true(&open_parents).await? {
            return Ok(list(vec![]));
        }
        let task_id = call(
            world,
            "builtins:str",
            Args::new([{
                let first_5 = call(
                    world,
                    "hermes_cli.kanban_diagnostics:_task_field",
                    Args::new([task.clone(), text("id")]),
                )
                .await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        let parent_ids = list({
            let mut all_6 = Vec::new();
            let mut each_7 = Each::of(world, &open_parents).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let parent = thing_8;
                all_6.push(
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &parent, &text("id")).await?]),
                    )
                    .await?,
                );
            }
            all_6
        });
        let seen_at = {
            let first_9 = call(
                world,
                "builtins:int",
                Args::new([{
                    let first_10 = call(
                        world,
                        "hermes_cli.kanban_diagnostics:_task_field",
                        Args::new([task.clone(), text("started_at")]).with("default", Val::Int(0)),
                    )
                    .await?;
                    if world.is_true(&first_10).await? {
                        first_10
                    } else {
                        Val::Int(0)
                    }
                }]),
            )
            .await?;
            if world.is_true(&first_9).await? {
                first_9
            } else {
                now.clone()
            }
        };
        Ok(list(vec![call(world, "hermes_cli.kanban_diagnostics:Diagnostic", Args::default().with("kind", text("running_with_open_parents")).with("severity", text("warning")).with("title", { let mut shown_11 = String::new();
shown_11.push_str("Running while ");
shown_11 += &shown(world, &call(world, "builtins:len", Args::new([parent_ids.clone()])).await?, ' ', "").await?;
shown_11.push_str(" parent(s) are not done");
Val::from(shown_11) }).with("detail", text("This card is running concurrently with a parent it declares a dependency on, so the parent's work is not serialised ahead of it and completion will be refused until every parent is done or archived. Finish the parent, or unlink the edge if it was never meant to gate this run.")).with("actions", list(vec![call(world, "hermes_cli.kanban_diagnostics:_cli_hint", Args::new([text("Unlink the parent that should not gate this run"), { let mut shown_12 = String::new();
shown_12.push_str("hermes kanban unlink ");
shown_12 += &shown(world, &item(world, &parent_ids, &Val::Int(0)).await?, ' ', "").await?;
shown_12.push_str(" ");
shown_12 += &shown(world, &task_id, ' ', "").await?;
Val::from(shown_12) }])).await?])).with("first_seen_at", seen_at.clone()).with("last_seen_at", now.clone()).with("count", call(world, "builtins:len", Args::new([parent_ids.clone()])).await?).with("data", { let new_13 = NewDict::default();
new_13.put(text("open_parents"), list({ let mut all_14 = Vec::new();
let mut each_15 = Each::of(world, &open_parents).await?;
while let Some(thing_16) = each_15.next(world).await? {
let p = thing_16;
all_14.push({ let new_17 = NewDict::default();
new_17.put(text("id"), item(world, &p, &text("id")).await?);
new_17.put(text("status"), world.call(&p, "get", Args::new([text("status")])).await?);
new_17.done() });
}
all_14 }));
new_13.done() })).await?]))
    })
}

/// `hermes_cli.kanban_diagnostics:_rule_stuck_in_blocked`
fn rule_stuck_in_blocked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let events = locals.take("events");
        let now = locals.take("now");
        let cfg = locals.take("cfg");
        let hours = call(
            world,
            "builtins:float",
            Args::new([world
                .call(
                    &cfg,
                    "get",
                    Args::new([text("blocked_stale_hours"), Val::Int(24)]),
                )
                .await?]),
        )
        .await?;
        if !equal(
            world,
            &call(
                world,
                "hermes_cli.kanban_diagnostics:_task_field",
                Args::new([task.clone(), text("status")]),
            )
            .await?,
            &text("blocked"),
        )
        .await?
        {
            return Ok(list(vec![]));
        }
        let last_blocked_ts = call(
            world,
            "hermes_cli.kanban_diagnostics:_latest_event_ts",
            Args::new([events.clone(), set(world, vec![text("blocked")]).await?]),
        )
        .await?;
        if equal(world, &last_blocked_ts, &Val::Int(0)).await? {
            return Ok(list(vec![]));
        }
        let age_hours = op(
            world,
            Op::Div,
            &op(world, Op::Sub, &now, &last_blocked_ts).await?,
            &Val::Float(3600.0),
        )
        .await?;
        if ordered(world, &age_hours, &hours, std::cmp::Ordering::is_lt).await? {
            return Ok(list(vec![]));
        }
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &events).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let ev = thing_4;
                if (contains(
                    world,
                    &set(world, vec![text("commented"), text("unblocked")]).await?,
                    &call(
                        world,
                        "hermes_cli.kanban_diagnostics:_event_kind",
                        Args::new([ev.clone()]),
                    )
                    .await?,
                )
                .await?)
                    && (ordered(
                        world,
                        &call(
                            world,
                            "hermes_cli.kanban_diagnostics:_event_ts",
                            Args::new([ev.clone()]),
                        )
                        .await?,
                        &last_blocked_ts,
                        std::cmp::Ordering::is_gt,
                    )
                    .await?)
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            return Ok(list(vec![]));
        }
        Ok(list(vec![call(world, "hermes_cli.kanban_diagnostics:Diagnostic", Args::default().with("kind", text("stuck_in_blocked")).with("severity", text("warning")).with("title", { let mut shown_5 = String::new();
shown_5.push_str("Task has been blocked for ");
shown_5 += &shown(world, &call(world, "builtins:int", Args::new([age_hours.clone()])).await?, ' ', "").await?;
shown_5.push_str("h");
Val::from(shown_5) }).with("detail", { let mut shown_6 = String::new();
shown_6.push_str("This task transitioned to blocked ");
shown_6 += &shown(world, &call(world, "builtins:int", Args::new([age_hours.clone()])).await?, ' ', "").await?;
shown_6.push_str("h ago and has had no comments or unblock attempts since. Blocked tasks are waiting for human input — check the block reason and either unblock with feedback or answer with a comment.");
Val::from(shown_6) }).with("actions", list(vec![call(world, "hermes_cli.kanban_diagnostics:DiagnosticAction", Args::default().with("kind", text("comment")).with("label", text("Add a comment / unblock the task")).with("suggested", Val::Bool(true))).await?])).with("first_seen_at", last_blocked_ts.clone()).with("last_seen_at", last_blocked_ts.clone()).with("count", Val::Int(1)).with("data", { let new_7 = NewDict::default();
new_7.put(text("blocked_at"), last_blocked_ts.clone());
new_7.put(text("age_hours"), call(world, "builtins:round", Args::new([age_hours.clone(), Val::Int(1)])).await?);
new_7.done() })).await?]))
    })
}

/// `hermes_cli.kanban_diagnostics:_rule_block_unblock_cycling`
fn rule_block_unblock_cycling(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let events = locals.take("events");
        let now = locals.take("now");
        let cfg = locals.take("cfg");
        let threshold = call(
            world,
            "hermes_cli.kanban_diagnostics:_positive_int",
            Args::new([
                world
                    .call(&cfg, "get", Args::new([text("block_cycle_threshold")]))
                    .await?,
                Val::Int(3),
            ]),
        )
        .await?;
        let window_seconds = call(
            world,
            "builtins:float",
            Args::new([world
                .call(
                    &cfg,
                    "get",
                    Args::new([
                        text("block_cycle_window_seconds"),
                        op(world, Op::Mul, &Val::Int(24), &Val::Int(3600)).await?,
                    ]),
                )
                .await?]),
        )
        .await?;
        let cycle_cutoff = op(world, Op::Sub, &now, &window_seconds).await?;
        let mut cycles = Val::Int(0);
        let mut seen_unblock_since_last_cycle = Val::Bool(false);
        let mut initial_blocked_ts = Val::Int(0);
        let mut last_cycle_blocked_ts = Val::Int(0);
        let mut each_1 = Each::of(world, &events).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let ev = thing_2;
            let ts = call(
                world,
                "hermes_cli.kanban_diagnostics:_event_ts",
                Args::new([ev.clone()]),
            )
            .await?;
            if ordered(world, &ts, &cycle_cutoff, std::cmp::Ordering::is_lt).await? {
                continue;
            }
            let kind = call(
                world,
                "hermes_cli.kanban_diagnostics:_event_kind",
                Args::new([ev.clone()]),
            )
            .await?;
            if equal(world, &kind, &text("blocked")).await? {
                if equal(world, &initial_blocked_ts, &Val::Int(0)).await? {
                    initial_blocked_ts = ts.clone();
                }
                if world.is_true(&seen_unblock_since_last_cycle).await? {
                    cycles = change(world, Op::Add, &cycles, &Val::Int(1)).await?;
                    last_cycle_blocked_ts = ts.clone();
                    seen_unblock_since_last_cycle = Val::Bool(false);
                }
            } else if equal(world, &kind, &text("unblocked")).await? {
                seen_unblock_since_last_cycle = Val::Bool(true);
            }
        }
        if ordered(world, &cycles, &threshold, std::cmp::Ordering::is_lt).await? {
            return Ok(list(vec![]));
        }
        let task_id = call(
            world,
            "hermes_cli.kanban_diagnostics:_task_field",
            Args::new([task.clone(), text("id")]),
        )
        .await?;
        let actions = list(vec![]);
        if world.is_true(&task_id).await? {
            let cmd = {
                let mut shown_3 = String::new();
                shown_3.push_str("hermes kanban events ");
                shown_3 += &shown(world, &task_id, ' ', "").await?;
                Val::from(shown_3)
            };
            world
                .call(
                    &actions,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.kanban_diagnostics:_cli_hint",
                        Args::new([
                            {
                                let mut shown_4 = String::new();
                                shown_4.push_str("Check block reasons: ");
                                shown_4 += &shown(world, &cmd, ' ', "").await?;
                                Val::from(shown_4)
                            },
                            cmd.clone(),
                        ])
                        .with("suggested", Val::Bool(true)),
                    )
                    .await?]),
                )
                .await?;
        }
        Ok(list(vec![call(world, "hermes_cli.kanban_diagnostics:Diagnostic", Args::default().with("kind", text("block_unblock_cycling")).with("severity", text("warning")).with("title", { let mut shown_5 = String::new();
shown_5.push_str("Task block→unblock cycled ");
shown_5 += &shown(world, &cycles, ' ', "").await?;
shown_5.push_str("x in ");
shown_5 += &shown(world, &call(world, "builtins:int", Args::new([op(world, Op::Div, &window_seconds, &Val::Int(3600)).await?])).await?, ' ', "").await?;
shown_5.push_str("h");
Val::from(shown_5) }).with("detail", { let mut shown_6 = String::new();
shown_6.push_str("This task has been blocked ");
shown_6 += &shown(world, &cycles, ' ', "").await?;
shown_6.push_str(" times after being unblocked, suggesting the unblock is not addressing the root cause and the worker keeps hitting the same wall. Review the block reasons in the event history; a different intervention (reassign, change scope, archive) may be needed.");
Val::from(shown_6) }).with("actions", actions.clone()).with("first_seen_at", if world.is_true(&initial_blocked_ts).await? { call(world, "builtins:int", Args::new([initial_blocked_ts.clone()])).await? } else { call(world, "builtins:int", Args::new([now.clone()])).await? }).with("last_seen_at", if world.is_true(&last_cycle_blocked_ts).await? { call(world, "builtins:int", Args::new([last_cycle_blocked_ts.clone()])).await? } else { call(world, "builtins:int", Args::new([now.clone()])).await? }).with("count", cycles.clone()).with("data", { let new_7 = NewDict::default();
new_7.put(text("cycles"), cycles.clone());
new_7.put(text("window_seconds"), call(world, "builtins:int", Args::new([window_seconds.clone()])).await?);
new_7.done() })).await?]))
    })
}

/// `hermes_cli.kanban_diagnostics:_rule_stranded_in_ready`
fn rule_stranded_in_ready(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let events = locals.take("events");
        let now = locals.take("now");
        let cfg = locals.take("cfg");
        let threshold_seconds = call(
            world,
            "builtins:float",
            Args::new([world
                .call(
                    &cfg,
                    "get",
                    Args::new([
                        text("stranded_threshold_seconds"),
                        op(world, Op::Mul, &Val::Int(30), &Val::Int(60)).await?,
                    ]),
                )
                .await?]),
        )
        .await?;
        if !equal(
            world,
            &call(
                world,
                "hermes_cli.kanban_diagnostics:_task_field",
                Args::new([task.clone(), text("status")]),
            )
            .await?,
            &text("ready"),
        )
        .await?
        {
            return Ok(list(vec![]));
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban_diagnostics:_task_field",
                    Args::new([task.clone(), text("claim_lock")]),
                )
                .await?,
            )
            .await?
        {
            return Ok(list(vec![]));
        }
        let assignee = {
            let first_1 = call(
                world,
                "hermes_cli.kanban_diagnostics:_task_field",
                Args::new([task.clone(), text("assignee")]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("")
            }
        };
        if !(world
            .is_true(&world.call(&assignee, "strip", Args::default()).await?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        let mut last_ready_ts = call(
            world,
            "hermes_cli.kanban_diagnostics:_latest_event_ts",
            Args::new([
                events.clone(),
                set(
                    world,
                    vec![
                        text("created"),
                        text("promoted"),
                        text("reclaimed"),
                        text("unblocked"),
                    ],
                )
                .await?,
            ]),
        )
        .await?;
        if equal(world, &last_ready_ts, &Val::Int(0)).await? {
            last_ready_ts = call(
                world,
                "builtins:int",
                Args::new([{
                    let first_2 = call(
                        world,
                        "hermes_cli.kanban_diagnostics:_task_field",
                        Args::new([task.clone(), text("created_at")]).with("default", Val::Int(0)),
                    )
                    .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        Val::Int(0)
                    }
                }]),
            )
            .await?;
        }
        if equal(world, &last_ready_ts, &Val::Int(0)).await? {
            return Ok(list(vec![]));
        }
        let age_seconds = op(world, Op::Sub, &now, &last_ready_ts).await?;
        if ordered(
            world,
            &age_seconds,
            &threshold_seconds,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Ok(list(vec![]));
        }
        let age_str = if ordered(
            world,
            &age_seconds,
            &Val::Int(3600),
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            {
                let mut shown_3 = String::new();
                shown_3 += &shown(
                    world,
                    &op(world, Op::Div, &age_seconds, &Val::Int(3600)).await?,
                    ' ',
                    ".1f",
                )
                .await?;
                shown_3.push_str("h");
                Val::from(shown_3)
            }
        } else {
            {
                let mut shown_4 = String::new();
                shown_4 += &shown(
                    world,
                    &call(
                        world,
                        "builtins:int",
                        Args::new([op(world, Op::Div, &age_seconds, &Val::Int(60)).await?]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_4.push_str("m");
                Val::from(shown_4)
            }
        };
        let mut severity = Val::None;
        if ordered(
            world,
            &age_seconds,
            &op(world, Op::Mul, &threshold_seconds, &Val::Int(6)).await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            severity = text("critical");
        } else if ordered(
            world,
            &age_seconds,
            &op(world, Op::Mul, &threshold_seconds, &Val::Int(2)).await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            severity = text("error");
        } else {
            severity = text("warning");
        }
        let actions = list(vec![
            call(
                world,
                "hermes_cli.kanban_diagnostics:DiagnosticAction",
                Args::default()
                    .with("kind", text("reassign"))
                    .with("label", text("Reassign to a different worker"))
                    .with("payload", {
                        let new_5 = NewDict::default();
                        new_5.put(text("current_assignee"), assignee.clone());
                        new_5.done()
                    }),
            )
            .await?,
            call(
                world,
                "hermes_cli.kanban_diagnostics:_cli_hint",
                Args::new([
                    text("Check dispatcher status"),
                    text("hermes kanban diagnostics"),
                ]),
            )
            .await?,
        ]);
        Ok(list(vec![call(world, "hermes_cli.kanban_diagnostics:Diagnostic", Args::default().with("kind", text("stranded_in_ready")).with("severity", severity.clone()).with("title", { let mut shown_6 = String::new();
shown_6.push_str("Ready for ");
shown_6 += &shown(world, &age_str, ' ', "").await?;
shown_6.push_str(" with no worker");
Val::from(shown_6) }).with("detail", { let mut shown_7 = String::new();
shown_7.push_str("This task has been ready for ");
shown_7 += &shown(world, &age_str, ' ', "").await?;
shown_7.push_str(" but nothing has claimed it. Common causes: assignee ");
shown_7 += &shown(world, &assignee, 'r', "").await?;
shown_7.push_str(" is misspelled, the profile was deleted, or the external worker pool for this lane is down. Confirm the assignee is correct and that a worker is actually polling for it.");
Val::from(shown_7) }).with("actions", actions.clone()).with("first_seen_at", last_ready_ts.clone()).with("last_seen_at", last_ready_ts.clone()).with("count", Val::Int(1)).with("data", { let new_8 = NewDict::default();
new_8.put(text("ready_since"), last_ready_ts.clone());
new_8.put(text("age_seconds"), call(world, "builtins:int", Args::new([age_seconds.clone()])).await?);
new_8.put(text("assignee"), assignee.clone());
new_8.put(text("threshold_seconds"), call(world, "builtins:int", Args::new([threshold_seconds.clone()])).await?);
new_8.done() })).await?]))
    })
}

/// `hermes_cli.kanban_diagnostics:_rule_stale_running`
fn rule_stale_running(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let events = locals.take("events");
        let now = locals.take("now");
        let cfg = locals.take("cfg");
        let grace_seconds = call(
            world,
            "builtins:float",
            Args::new([world
                .call(
                    &cfg,
                    "get",
                    Args::new([
                        text("stale_running_grace_seconds"),
                        op(world, Op::Mul, &Val::Int(60), &Val::Int(60)).await?,
                    ]),
                )
                .await?]),
        )
        .await?;
        if !equal(
            world,
            &call(
                world,
                "hermes_cli.kanban_diagnostics:_task_field",
                Args::new([task.clone(), text("status")]),
            )
            .await?,
            &text("running"),
        )
        .await?
        {
            return Ok(list(vec![]));
        }
        let kb = world.look_up("hermes_cli.kanban_db").await?;
        let expires = world
            .call(
                &kb,
                "_to_epoch",
                Args::new([call(
                    world,
                    "hermes_cli.kanban_diagnostics:_task_field",
                    Args::new([task.clone(), text("claim_expires"), Val::None]),
                )
                .await?]),
            )
            .await?;
        if expires.is_none()
            || (ordered(
                world,
                &op(world, Op::Sub, &now, &expires).await?,
                &grace_seconds,
                std::cmp::Ordering::is_lt,
            )
            .await?)
        {
            return Ok(list(vec![]));
        }
        let lock = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = call(
                    world,
                    "hermes_cli.kanban_diagnostics:_task_field",
                    Args::new([task.clone(), text("claim_lock"), text("")]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &lock,
                        "startswith",
                        Args::new([world.call(&kb, "_host_prefix", Args::default()).await?]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(list(vec![]));
        }
        let hb = world
            .call(
                &kb,
                "_to_epoch",
                Args::new([call(
                    world,
                    "hermes_cli.kanban_diagnostics:_task_field",
                    Args::new([task.clone(), text("last_heartbeat_at"), Val::None]),
                )
                .await?]),
            )
            .await?;
        if !hb.is_none()
            && (ordered(
                world,
                &op(world, Op::Sub, &now, &hb).await?,
                &world
                    .get(&kb, "DEFAULT_CLAIM_HEARTBEAT_MAX_STALE_SECONDS")
                    .await?,
                std::cmp::Ordering::is_le,
            )
            .await?)
        {
            return Ok(list(vec![]));
        }
        let worker_alive = world
            .look_up("hermes_cli.kanban_db_dispatch:_worker_alive")
            .await?;
        let recorded = list(vec![Val::tuple([
            call(
                world,
                "hermes_cli.kanban_diagnostics:_task_field",
                Args::new([task.clone(), text("worker_pid"), Val::None]),
            )
            .await?,
            call(
                world,
                "hermes_cli.kanban_diagnostics:_task_field",
                Args::new([task.clone(), text("worker_started_at"), Val::None]),
            )
            .await?,
        ])]);
        let run_id = call(
            world,
            "hermes_cli.kanban_diagnostics:_task_field",
            Args::new([task.clone(), text("current_run_id"), Val::None]),
        )
        .await?;
        let mut payload = Val::None;
        let mut each_2 = Each::of(world, &events).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let ev = thing_3;
            if !run_id.is_none()
                && (!equal(
                    world,
                    &call(
                        world,
                        "hermes_cli.kanban_diagnostics:_task_field",
                        Args::new([ev.clone(), text("run_id"), Val::None]),
                    )
                    .await?,
                    &run_id,
                )
                .await?)
            {
                continue;
            }
            if contains(
                world,
                &set(world, vec![text("spawned"), text("worker_bound")]).await?,
                &call(
                    world,
                    "hermes_cli.kanban_diagnostics:_event_kind",
                    Args::new([ev.clone()]),
                )
                .await?,
            )
            .await?
            {
                payload = call(
                    world,
                    "hermes_cli.kanban_diagnostics:_parse_payload",
                    Args::new([ev.clone()]),
                )
                .await?;
                world
                    .call(
                        &recorded,
                        "append",
                        Args::new([Val::tuple([
                            world
                                .call(&payload, "get", Args::new([text("pid")]))
                                .await?,
                            world
                                .call(&payload, "get", Args::new([text("started_at")]))
                                .await?,
                        ])]),
                    )
                    .await?;
            }
        }
        let pids = call(
            world,
            "builtins:sorted",
            Args::new([set(world, {
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(world, &recorded).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let [part_7, part_8] = unpack(world, &thing_6).await?;
                    let pid = part_7;
                    let _unused = part_8;
                    if !world.is_true(&pid).await? {
                        continue;
                    }
                    all_4.push(call(world, "builtins:int", Args::new([pid.clone()])).await?);
                }
                all_4
            })
            .await?]),
        )
        .await?;
        if {
            let mut found_9 = false;
            let mut each_11 = Each::of(world, &recorded).await?;
            'search_10: while let Some(thing_12) = each_11.next(world).await? {
                let [part_13, part_14] = unpack(world, &thing_12).await?;
                let pid = part_13;
                let started_at = part_14;
                if !world.is_true(&pid).await? {
                    continue;
                }
                if world
                    .is_true(
                        &world
                            .call(
                                &worker_alive,
                                "__call__",
                                Args::new([
                                    call(world, "builtins:int", Args::new([pid.clone()])).await?,
                                    started_at.clone(),
                                ]),
                            )
                            .await?,
                    )
                    .await?
                {
                    found_9 = true;
                    break 'search_10;
                }
            }
            found_9
        } {
            return Ok(list(vec![]));
        }
        let expired_seconds = op(world, Op::Sub, &now, &expires).await?;
        let age_str = if ordered(
            world,
            &expired_seconds,
            &Val::Int(3600),
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            {
                let mut shown_15 = String::new();
                shown_15 += &shown(
                    world,
                    &op(world, Op::Div, &expired_seconds, &Val::Int(3600)).await?,
                    ' ',
                    ".1f",
                )
                .await?;
                shown_15.push_str("h");
                Val::from(shown_15)
            }
        } else {
            {
                let mut shown_16 = String::new();
                shown_16 += &shown(
                    world,
                    &call(
                        world,
                        "builtins:int",
                        Args::new([op(world, Op::Div, &expired_seconds, &Val::Int(60)).await?]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_16.push_str("m");
                Val::from(shown_16)
            }
        };
        let mut severity = Val::None;
        if ordered(
            world,
            &expired_seconds,
            &op(world, Op::Mul, &grace_seconds, &Val::Int(6)).await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            severity = text("critical");
        } else if ordered(
            world,
            &expired_seconds,
            &op(world, Op::Mul, &grace_seconds, &Val::Int(2)).await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            severity = text("error");
        } else {
            severity = text("warning");
        }
        let task_id = call(
            world,
            "builtins:str",
            Args::new([{
                let first_17 = call(
                    world,
                    "hermes_cli.kanban_diagnostics:_task_field",
                    Args::new([task.clone(), text("id")]),
                )
                .await?;
                if world.is_true(&first_17).await? {
                    first_17
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        Ok(list(vec![call(world, "hermes_cli.kanban_diagnostics:Diagnostic", Args::default().with("kind", text("stale_running")).with("severity", severity.clone()).with("title", { let mut shown_18 = String::new();
shown_18.push_str("Running ");
shown_18 += &shown(world, &age_str, ' ', "").await?;
shown_18.push_str(" past its expired claim with no live worker");
Val::from(shown_18) }).with("detail", { let mut shown_19 = String::new();
shown_19.push_str("Nothing is executing this card and nothing has reclaimed it: the claim expired ");
shown_19 += &shown(world, &age_str, ' ', "").await?;
shown_19.push_str(" ago, no heartbeat arrived inside the last hour, and no pid recorded for the run (");
shown_19 += &shown(world, &{ let first_20 = world.call(&text(", "), "join", Args::new([list({ let mut all_21 = Vec::new();
let mut each_22 = Each::of(world, &pids).await?;
while let Some(thing_23) = each_22.next(world).await? {
let p = thing_23;
all_21.push(call(world, "builtins:str", Args::new([p.clone()])).await?);
}
all_21 })])).await?;
if world.is_true(&first_20).await? { first_20 } else { text("none") } }, ' ', "").await?;
shown_19.push_str(") is alive. The dispatcher declines a reclaim when the run's owner receipt never resolved, so the card can hold its profile's worker slot indefinitely while every card queued behind it stays deferred. Check the card's log, then reclaim it.");
Val::from(shown_19) }).with("actions", list(vec![call(world, "hermes_cli.kanban_diagnostics:DiagnosticAction", Args::default().with("kind", text("reclaim")).with("label", text("Reclaim the dead claim")).with("suggested", Val::Bool(true))).await?, call(world, "hermes_cli.kanban_diagnostics:_cli_hint", Args::new([text("Reclaim from the CLI"), { let mut shown_24 = String::new();
shown_24.push_str("hermes kanban reclaim ");
shown_24 += &shown(world, &task_id, ' ', "").await?;
Val::from(shown_24) }])).await?])).with("first_seen_at", expires.clone()).with("last_seen_at", expires.clone()).with("count", Val::Int(1)).with("data", { let new_25 = NewDict::default();
new_25.put(text("claim_expires"), expires.clone());
new_25.put(text("expired_seconds"), call(world, "builtins:int", Args::new([expired_seconds.clone()])).await?);
new_25.put(text("recorded_pids"), pids.clone());
new_25.put(text("last_heartbeat_at"), hb.clone());
new_25.put(text("grace_seconds"), call(world, "builtins:int", Args::new([grace_seconds.clone()])).await?);
new_25.done() })).await?]))
    })
}

/// `hermes_cli.kanban_diagnostics:_has_explicit_threshold`
fn has_explicit_threshold(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cfg = locals.take("cfg");
        Ok(Val::Bool(
            (contains(world, &cfg, &text("failure_threshold")).await?)
                || (contains(world, &cfg, &text("spawn_failure_threshold")).await?),
        ))
    })
}

/// `hermes_cli.kanban_diagnostics:config_from_kanban_config`
fn config_from_kanban_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut kanban_cfg = locals.take("kanban_cfg");
        kanban_cfg = {
            let first_1 = kanban_cfg.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let diag_cfg = call(
            world,
            "builtins:dict",
            Args::new([{
                let first_2 = world
                    .call(&kanban_cfg, "get", Args::new([text("diagnostics")]))
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    NewDict::default().done()
                }
            }]),
        )
        .await?;
        world
            .call(
                &diag_cfg,
                "setdefault",
                Args::new([
                    text("failure_limit"),
                    world
                        .call(
                            &kanban_cfg,
                            "get",
                            Args::new([
                                text("failure_limit"),
                                item(
                                    world,
                                    &world
                                        .look_up("hermes_cli.kanban_diagnostics:DEFAULT_CONFIG")
                                        .await?,
                                    &text("failure_threshold"),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                ]),
            )
            .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban_diagnostics:_has_explicit_threshold",
                    Args::new([diag_cfg.clone()]),
                )
                .await?,
            )
            .await?)
        {
            put_item(
                world,
                &diag_cfg,
                &text("failure_threshold"),
                item(world, &diag_cfg, &text("failure_limit")).await?,
            )
            .await?;
        }
        Ok(diag_cfg.clone())
    })
}

/// `hermes_cli.kanban_diagnostics:config_from_runtime_config`
fn config_from_runtime_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut raw_config = locals.take("raw_config");
        raw_config = {
            let first_1 = raw_config.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        if !(world
            .is_instance(&raw_config, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(NewDict::default().done());
        }
        let cfg = NewDict::default().done();
        let kanban_cfg = world
            .call(&raw_config, "get", Args::new([text("kanban")]))
            .await?;
        if world
            .is_instance(&kanban_cfg, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(
                    &cfg,
                    "update",
                    Args::new([call(
                        world,
                        "hermes_cli.kanban_diagnostics:config_from_kanban_config",
                        Args::new([kanban_cfg.clone()]),
                    )
                    .await?]),
                )
                .await?;
            put_item(world, &cfg, &text("kanban"), kanban_cfg.clone()).await?;
        }
        let mut each_2 = Each::of(world, &Val::tuple([text("auxiliary"), text("model")])).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let key = thing_3;
            let value = world
                .call(&raw_config, "get", Args::new([key.clone()]))
                .await?;
            if !value.is_none() {
                put_item(world, &cfg, &key, value.clone()).await?;
            }
        }
        Ok(cfg.clone())
    })
}

/// `hermes_cli.kanban_diagnostics:compute_task_diagnostics`
fn compute_task_diagnostics(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let events = locals.take("events");
        let runs = locals.take("runs");
        let now = locals.take("now");
        let mut config = locals.take("config");
        let graph = locals.take("graph");
        let now_ts = call(
            world,
            "builtins:int",
            Args::new([if !now.is_none() {
                now.clone()
            } else {
                call(world, "time:time", Args::default()).await?
            }]),
        )
        .await?;
        config = {
            let first_1 = config.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let cfg = {
            let new_2 = NewDict::default();
            new_2
                .all(
                    &world
                        .look_up("hermes_cli.kanban_diagnostics:DEFAULT_CONFIG")
                        .await?,
                    world,
                )
                .await?;
            new_2.all(&config, world).await?;
            new_2.done()
        };
        if !graph.is_none() {
            put_item(world, &cfg, &text("_graph"), graph.clone()).await?;
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban_diagnostics:_has_explicit_threshold",
                    Args::new([config.clone()]),
                )
                .await?,
            )
            .await?)
            && (contains(world, &config, &text("failure_limit")).await?)
        {
            put_item(
                world,
                &cfg,
                &text("failure_threshold"),
                call(
                    world,
                    "hermes_cli.kanban_diagnostics:_positive_int",
                    Args::new([
                        world
                            .call(&config, "get", Args::new([text("failure_limit")]))
                            .await?,
                        item(
                            world,
                            &world
                                .look_up("hermes_cli.kanban_diagnostics:DEFAULT_CONFIG")
                                .await?,
                            &text("failure_threshold"),
                        )
                        .await?,
                    ]),
                )
                .await?,
            )
            .await?;
        }
        let out = list(vec![]);
        let mut each_3 = Each::of(
            world,
            &world
                .look_up("hermes_cli.kanban_diagnostics:_RULES")
                .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let rule = thing_4;
            let mut done_5 = block(async {
                world
                    .call(
                        &out,
                        "extend",
                        Args::new([world
                            .call(
                                &rule,
                                "__call__",
                                Args::new([
                                    task.clone(),
                                    events.clone(),
                                    runs.clone(),
                                    now_ts.clone(),
                                    cfg.clone(),
                                ]),
                            )
                            .await?]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    done_5 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
        }
        let severity_idx = Shared::of({
            let new_7 = NewDict::default();
            let mut each_8 = Each::of(
                world,
                &call(
                    world,
                    "builtins:enumerate",
                    Args::new([world
                        .look_up("hermes_cli.kanban_diagnostics:SEVERITY_ORDER")
                        .await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let [part_10, part_11] = unpack(world, &thing_9).await?;
                let i = part_10;
                let s = part_11;
                new_7.put(s.clone(), i.clone());
            }
            new_7.done()
        });
        world
            .call(
                &out,
                "sort",
                Args::default().with(
                    "key",
                    world.closure(
                        "hermes_cli.kanban_diagnostics:compute_task_diagnostics.<locals>.<lambda>",
                        &[],
                        compute_task_diagnostics_lambda,
                        vec![Param {
                            name: "d",
                            kind: "",
                            default: None,
                        }],
                        &[("severity_idx", &severity_idx)],
                    ),
                ),
            )
            .await?;
        Ok(out.clone())
    })
}

/// `hermes_cli.kanban_diagnostics:compute_task_diagnostics.<locals>.<lambda>`
fn compute_task_diagnostics_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let d = locals.take("d");
        let severity_idx = locals.shared("severity_idx");
        Ok(Val::tuple([
            negative(
                world,
                &world
                    .call(
                        &severity_idx.get(),
                        "get",
                        Args::new([world.get(&d, "severity").await?, Val::Int(-1)]),
                    )
                    .await?,
            )
            .await?,
            negative(world, &{
                let first_1 = world.get(&d, "last_seen_at").await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::Int(0)
                }
            })
            .await?,
        ]))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.kanban_diagnostics:severity_at_or_above",
        severity_at_or_above
    ),
    code!(
        "hermes_cli.kanban_diagnostics:DiagnosticAction.to_dict",
        diagnostic_action_to_dict
    ),
    code!(
        "hermes_cli.kanban_diagnostics:Diagnostic.to_dict",
        diagnostic_to_dict
    ),
    code!("hermes_cli.kanban_diagnostics:_task_field", task_field),
    code!(
        "hermes_cli.kanban_diagnostics:_parse_payload",
        parse_payload
    ),
    code!("hermes_cli.kanban_diagnostics:_event_kind", event_kind),
    code!("hermes_cli.kanban_diagnostics:_event_ts", event_ts),
    code!("hermes_cli.kanban_diagnostics:_first_field", first_field),
    code!(
        "hermes_cli.kanban_diagnostics:_latest_event_ts",
        latest_event_ts
    ),
    code!(
        "hermes_cli.kanban_diagnostics:_latest_gave_up_is_terminal_provider",
        latest_gave_up_is_terminal_provider
    ),
    code!("hermes_cli.kanban_diagnostics:_cli_hint", cli_hint),
    code!(
        "hermes_cli.kanban_diagnostics:_log_hint_action",
        log_hint_action
    ),
    code!(
        "hermes_cli.kanban_diagnostics:_error_snippet",
        error_snippet
    ),
    code!(
        "hermes_cli.kanban_diagnostics:_active_hallucination_events",
        active_hallucination_events
    ),
    code!(
        "hermes_cli.kanban_diagnostics:_unique_payload_ids",
        unique_payload_ids
    ),
    code!(
        "hermes_cli.kanban_diagnostics:_generic_recovery_actions",
        generic_recovery_actions
    ),
    code!("hermes_cli.kanban_diagnostics:_is_running", is_running),
    code!(
        "hermes_cli.kanban_diagnostics:_runs_newest_first",
        runs_newest_first
    ),
    code!(
        "hermes_cli.kanban_diagnostics:_runs_newest_first.<locals>.<lambda>",
        runs_newest_first_lambda
    ),
    code!(
        "hermes_cli.kanban_diagnostics:_aux_slot_explicit",
        aux_slot_explicit
    ),
    code!(
        "hermes_cli.kanban_diagnostics:_main_model_visible",
        main_model_visible
    ),
    code!(
        "hermes_cli.kanban_diagnostics:triage_aux_status",
        triage_aux_status
    ),
    code!("hermes_cli.kanban_diagnostics:_positive_int", positive_int),
    code!(
        "hermes_cli.kanban_diagnostics:_rule_hallucinated_cards",
        rule_hallucinated_cards
    ),
    code!(
        "hermes_cli.kanban_diagnostics:_rule_triage_aux_unavailable",
        rule_triage_aux_unavailable
    ),
    code!(
        "hermes_cli.kanban_diagnostics:_rule_prose_phantom_refs",
        rule_prose_phantom_refs
    ),
    code!(
        "hermes_cli.kanban_diagnostics:_failure_threshold",
        failure_threshold
    ),
    code!(
        "hermes_cli.kanban_diagnostics:_rule_repeated_failures",
        rule_repeated_failures
    ),
    code!(
        "hermes_cli.kanban_diagnostics:_rule_repeated_crashes",
        rule_repeated_crashes
    ),
    code!(
        "hermes_cli.kanban_diagnostics:_rule_review_dependency_deadlock",
        rule_review_dependency_deadlock
    ),
    code!(
        "hermes_cli.kanban_diagnostics:_rule_running_with_open_parents",
        rule_running_with_open_parents
    ),
    code!(
        "hermes_cli.kanban_diagnostics:_rule_stuck_in_blocked",
        rule_stuck_in_blocked
    ),
    code!(
        "hermes_cli.kanban_diagnostics:_rule_block_unblock_cycling",
        rule_block_unblock_cycling
    ),
    code!(
        "hermes_cli.kanban_diagnostics:_rule_stranded_in_ready",
        rule_stranded_in_ready
    ),
    code!(
        "hermes_cli.kanban_diagnostics:_rule_stale_running",
        rule_stale_running
    ),
    code!(
        "hermes_cli.kanban_diagnostics:_has_explicit_threshold",
        has_explicit_threshold
    ),
    code!(
        "hermes_cli.kanban_diagnostics:config_from_kanban_config",
        config_from_kanban_config
    ),
    code!(
        "hermes_cli.kanban_diagnostics:config_from_runtime_config",
        config_from_runtime_config
    ),
    code!(
        "hermes_cli.kanban_diagnostics:compute_task_diagnostics",
        compute_task_diagnostics
    ),
    code!(
        "hermes_cli.kanban_diagnostics:compute_task_diagnostics.<locals>.<lambda>",
        compute_task_diagnostics_lambda
    ),
];
