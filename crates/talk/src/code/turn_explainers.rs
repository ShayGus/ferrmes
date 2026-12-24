//! `agent.turn_explainers` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.turn_explainers:empty_response_explanation`
fn empty_response_explanation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let model = locals.take("model");
        call(
            world,
            "agent.turn_explainers:t",
            Args::new([text("explainer.empty_response")]).with("model", {
                let first_1 = model.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    call(
                        world,
                        "agent.turn_explainers:t",
                        Args::new([text("explainer.shared.the_model")]),
                    )
                    .await?
                }
            }),
        )
        .await
    })
}

/// `agent.turn_explainers:_persistence_explanation_keys`
fn persistence_explanation_keys(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cause = locals.take("cause");
        let tools_may_have_run = locals.take("tools_may_have_run");
        let key = if contains(
            world,
            &world
                .look_up("agent.turn_explainers:_PERSISTENCE_CAUSES")
                .await?,
            &cause,
        )
        .await?
        {
            {
                let mut shown_1 = String::new();
                shown_1.push_str("explainer.persistence.");
                shown_1 += &shown(world, &cause, ' ', "").await?;
                Val::from(shown_1)
            }
        } else {
            text("explainer.persistence.default")
        };
        if !world.is_true(&tools_may_have_run).await? {
            return Ok(Val::tuple([key.clone()]));
        }
        if (contains(
            world,
            &world
                .look_up("agent.turn_explainers:_RECOVERY_CAUSES")
                .await?,
            &cause,
        )
        .await?)
            || (equal(world, &key, &text("explainer.persistence.default")).await?)
        {
            return Ok(Val::tuple([
                key.clone(),
                text("explainer.persistence.tool_round_check"),
            ]));
        }
        Ok(Val::tuple([
            if equal(world, &cause, &text("locked")).await? {
                text("explainer.persistence.tool_round_busy")
            } else {
                text("explainer.persistence.tool_round")
            },
        ]))
    })
}

/// `agent.turn_explainers:_file_mutation_identity`
fn file_mutation_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let task_id = locals.take("task_id");
        let mut resolved = Val::None;
        let mut done_1 = block(async {
            let resolve_path_for_task = world
                .look_up("terminal_backends.workspace_paths:_resolve_path_for_task")
                .await?;
            resolved = call(
                world,
                "builtins:str",
                Args::new([world
                    .call(
                        &resolve_path_for_task,
                        "__call__",
                        Args::new([path.clone(), {
                            let first_2 = task_id.clone();
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                text("default")
                            }
                        }]),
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
                    resolved = call(
                        world,
                        "posixpath:abspath",
                        Args::new([
                            call(world, "posixpath:expanduser", Args::new([path.clone()])).await?,
                        ]),
                    )
                    .await?;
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
        call(
            world,
            "posixpath:normcase",
            Args::new([call(world, "posixpath:normpath", Args::new([resolved.clone()])).await?]),
        )
        .await
    })
}

/// `agent.turn_explainers:_file_stat_signature`
fn file_stat_signature(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let identity = locals.take("identity");
        let mut st = Val::None;
        let mut done_1 = block(async {
            st = call(world, "os:stat", Args::new([identity.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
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
        Ok(Val::tuple([
            world.get(&st, "st_mtime_ns").await?,
            world.get(&st, "st_size").await?,
        ]))
    })
}

/// `agent.turn_explainers:_display_flag_enabled`
fn display_flag_enabled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        let env_var = locals.take("env_var");
        let config_key = locals.take("config_key");
        let cache_attr = locals.take("cache_attr");
        let mut done_1 = block(async {
            let env = call(world, "os:environ.get", Args::new([env_var.clone()])).await?;
            if !env.is_none() {
                return Ok(Flow::Return(Val::Bool(
                    !contains(
                        world,
                        &set(
                            world,
                            vec![text("0"), text("false"), text("no"), text("off")],
                        )
                        .await?,
                        &world
                            .call(
                                &world.call(&env, "strip", Args::default()).await?,
                                "lower",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?,
                )));
            }
            let cached = call(
                world,
                "builtins:getattr",
                Args::new([agent.clone(), cache_attr.clone(), Val::None]),
            )
            .await?;
            if !cached.is_none() {
                return Ok(Flow::Return(cached.clone()));
            }
            let mut cfg = Val::None;
            let mut done_2 = block(async {
                let load_config = world.look_up("hermes_cli.config:load_config").await?;
                cfg = {
                    let first_3 = world
                        .call(&load_config, "__call__", Args::default())
                        .await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        NewDict::default().done()
                    }
                };
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_2 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                    done_2 = block(async {
                        cfg = NewDict::default().done();
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_2? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            let display = if world
                .is_instance(&cfg, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(&cfg, "get", Args::new([text("display")]))
                    .await?
            } else {
                Val::None
            };
            let mut enabled = Val::None;
            if world
                .is_instance(&display, &world.name("builtins:dict")?)
                .await?
                && (contains(world, &display, &config_key).await?)
            {
                enabled = call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(&display, "get", Args::new([config_key.clone()]))
                        .await?]),
                )
                .await?;
            } else {
                enabled = Val::Bool(true);
            }
            call(
                world,
                "builtins:setattr",
                Args::new([agent.clone(), cache_attr.clone(), enabled.clone()]),
            )
            .await?;
            return Ok(Flow::Return(enabled.clone()));
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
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

/// `agent.turn_explainers:TurnExplainersMixin._record_file_mutation_result`
fn turn_explainers_mixin_record_file_mutation_result(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let tool_name = locals.take("tool_name");
        let args_ = locals.take("args");
        let result = locals.take("result");
        let is_error = locals.take("is_error");
        let task_id = locals.take("task_id");
        let host_feature_enabled = world.look_up("tools.context:host_feature_enabled").await?;
        if (!contains(
            world,
            &world
                .look_up("agent.turn_explainers:_FILE_MUTATING_TOOLS")
                .await?,
            &tool_name,
        )
        .await?)
            || !(world
                .is_true(
                    &world
                        .call(
                            &host_feature_enabled,
                            "__call__",
                            Args::new([text("file_mutation_bookkeeping")]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let state = call(
            world,
            "builtins:getattr",
            Args::new([this.clone(), text("_turn_failed_file_mutations"), Val::None]),
        )
        .await?;
        if state.is_none() {
            return Ok(Val::None);
        }
        let targets = call(
            world,
            "agent.turn_explainers:_extract_file_mutation_targets",
            Args::new([tool_name.clone(), args_.clone()]),
        )
        .await?;
        if !world.is_true(&targets).await? {
            return Ok(Val::None);
        }
        let landed = call(
            world,
            "agent.turn_explainers:file_mutation_result_landed",
            Args::new([tool_name.clone(), result.clone()]),
        )
        .await?;
        let mut landed_paths = Val::None;
        if world.is_true(&landed).await? {
            landed_paths = call(
                world,
                "agent.turn_explainers:_extract_landed_file_mutation_paths",
                Args::new([tool_name.clone(), args_.clone(), result.clone()]),
            )
            .await?;
            let changed = call(
                world,
                "builtins:getattr",
                Args::new([this.clone(), text("_turn_file_mutation_paths"), Val::None]),
            )
            .await?;
            if !changed.is_none() {
                world
                    .call(&changed, "update", Args::new([landed_paths.clone()]))
                    .await?;
            }
            let mgr = call(
                world,
                "builtins:getattr",
                Args::new([this.clone(), text("_checkpoint_mgr"), Val::None]),
            )
            .await?;
            if !mgr.is_none()
                && world
                    .is_true(
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([mgr.clone(), text("enabled"), Val::Bool(false)]),
                        )
                        .await?,
                    )
                    .await?
            {
                let container_backend_for_task = world
                    .look_up("terminal_backends.workspace_paths:container_backend_for_task")
                    .await?;
                if world
                    .call(
                        &container_backend_for_task,
                        "__call__",
                        Args::new([{
                            let first_6 = task_id.clone();
                            if world.is_true(&first_6).await? {
                                first_6
                            } else {
                                text("default")
                            }
                        }]),
                    )
                    .await?
                    .is_none()
                {
                    let mut each_1 = Each::of(world, &landed_paths).await?;
                    while let Some(thing_2) = each_1.next(world).await? {
                        let p = thing_2;
                        let scope_3 = call(
                            world,
                            "agent.turn_explainers:suppress",
                            Args::new([world.name("builtins:Exception")?]),
                        )
                        .await?;
                        enter(world, &scope_3).await?;
                        let done_4 = block(async {
                            world
                                .call(&mgr, "record_agent_write", Args::new([p.clone()]))
                                .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                        match leave(world, &scope_3, done_4).await? {
                            Flow::Next => {}
                            Flow::Return(value) => return Ok(value),
                            Flow::Break => break,
                            Flow::Continue => continue,
                        }
                    }
                }
            }
        }
        if world.is_true(&is_error).await? && !world.is_true(&landed).await? {
            let preview = call(
                world,
                "agent.turn_explainers:_extract_error_preview",
                Args::new([result.clone()]),
            )
            .await?;
            let mut each_7 = Each::of(world, &targets).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let path = thing_8;
                let identity = call(
                    world,
                    "agent.turn_explainers:_file_mutation_identity",
                    Args::new([path.clone(), task_id.clone()]),
                )
                .await?;
                world
                    .call(
                        &state,
                        "setdefault",
                        Args::new([path.clone(), {
                            let new_9 = NewDict::default();
                            new_9.put(text("tool"), tool_name.clone());
                            new_9.put(text("error_preview"), preview.clone());
                            new_9.put(text("identity"), identity.clone());
                            new_9.put(
                                text("stat"),
                                call(
                                    world,
                                    "agent.turn_explainers:_file_stat_signature",
                                    Args::new([identity.clone()]),
                                )
                                .await?,
                            );
                            new_9.done()
                        }]),
                    )
                    .await?;
            }
        } else {
            let cleared = set(world, {
                let mut all_10 = Vec::new();
                let mut each_11 = Each::of(
                    world,
                    &if world.is_true(&landed).await? {
                        landed_paths.clone()
                    } else {
                        targets.clone()
                    },
                )
                .await?;
                while let Some(thing_12) = each_11.next(world).await? {
                    let p_2 = thing_12;
                    all_10.push(
                        call(
                            world,
                            "agent.turn_explainers:_file_mutation_identity",
                            Args::new([p_2.clone(), task_id.clone()]),
                        )
                        .await?,
                    );
                }
                all_10
            })
            .await?;
            let mut each_13 = Each::of(
                world,
                &call(
                    world,
                    "builtins:list",
                    Args::new([world.call(&state, "items", Args::default()).await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_14) = each_13.next(world).await? {
                let [part_15, part_16] = unpack(world, &thing_14).await?;
                let path = part_15;
                let info = part_16;
                if contains(
                    world,
                    &cleared,
                    &world
                        .call(
                            &info,
                            "get",
                            Args::new([
                                text("identity"),
                                call(
                                    world,
                                    "agent.turn_explainers:_file_mutation_identity",
                                    Args::new([path.clone(), task_id.clone()]),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                )
                .await?
                {
                    world
                        .call(&state, "pop", Args::new([path.clone(), Val::None]))
                        .await?;
                }
            }
        }
        Ok(Val::None)
    })
}

/// `agent.turn_explainers:TurnExplainersMixin._file_mutations_still_failed`
fn turn_explainers_mixin_file_mutations_still_failed(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let failed = locals.take("failed");
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 =
                Each::of(world, &world.call(&failed, "items", Args::default()).await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let path = part_4;
                let info = part_5;
                if !((!contains(world, &info, &text("stat")).await?)
                    || (equal(
                        world,
                        &call(
                            world,
                            "agent.turn_explainers:_file_stat_signature",
                            Args::new([item(world, &info, &text("identity")).await?]),
                        )
                        .await?,
                        &item(world, &info, &text("stat")).await?,
                    )
                    .await?))
                {
                    continue;
                }
                new_1.put(path.clone(), info.clone());
            }
            new_1.done()
        })
    })
}

/// `agent.turn_explainers:TurnExplainersMixin._file_mutation_verifier_enabled`
fn turn_explainers_mixin_file_mutation_verifier_enabled(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "agent.turn_explainers:_display_flag_enabled",
            Args::new([this.clone()])
                .with("env_var", text("HERMES_FILE_MUTATION_VERIFIER"))
                .with("config_key", text("file_mutation_verifier"))
                .with("cache_attr", text("_file_mutation_verifier_enabled_cache")),
        )
        .await
    })
}

/// `agent.turn_explainers:TurnExplainersMixin._turn_completion_explainer_enabled`
fn turn_explainers_mixin_turn_completion_explainer_enabled(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "agent.turn_explainers:_display_flag_enabled",
            Args::new([this.clone()])
                .with("env_var", text("HERMES_TURN_COMPLETION_EXPLAINER"))
                .with("config_key", text("turn_completion_explainer"))
                .with(
                    "cache_attr",
                    text("_turn_completion_explainer_enabled_cache"),
                ),
        )
        .await
    })
}

/// `agent.turn_explainers:TurnExplainersMixin._neutralize_footer_paths`
fn turn_explainers_mixin_neutralize_footer_paths(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let text_ = locals.take("text");
        if !world.is_true(&text_).await? {
            return Ok(text_.clone());
        }
        world.call(&world.get(&cls, "_FOOTER_PATH_RE").await?, "sub", Args::new([world.closure("agent.turn_explainers:TurnExplainersMixin._neutralize_footer_paths.<locals>.<lambda>", &[], turn_explainers_mixin_neutralize_footer_paths_lambda, vec![Param { name: "m", kind: "", default: None }], &[]), text_.clone()])).await
    })
}

/// `agent.turn_explainers:TurnExplainersMixin._neutralize_footer_paths.<locals>.<lambda>`
fn turn_explainers_mixin_neutralize_footer_paths_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("`");
            shown_1 += &shown(
                world,
                &world.call(&m, "group", Args::new([Val::Int(0)])).await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("`");
            Val::from(shown_1)
        })
    })
}

/// `agent.turn_explainers:TurnExplainersMixin._format_file_mutation_failure_footer`
fn turn_explainers_mixin_format_file_mutation_failure_footer(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let failed = locals.take("failed");
        if !world.is_true(&failed).await? {
            return Ok(text(""));
        }
        let lines = list(vec![
            call(
                world,
                "agent.turn_explainers:t",
                Args::new([text("explainer.file_mutation.header")]).with(
                    "count",
                    call(world, "builtins:len", Args::new([failed.clone()])).await?,
                ),
            )
            .await?,
        ]);
        let shown_ = item(
            world,
            &call(
                world,
                "builtins:list",
                Args::new([world.call(&failed, "items", Args::default()).await?]),
            )
            .await?,
            &slice(world, Val::None, Val::Int(10), Val::None).await?,
        )
        .await?;
        let mut each_1 = Each::of(world, &shown_).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let path = part_3;
            let info = part_4;
            let preview = world
                .call(
                    &{
                        let first_5 = world
                            .call(&info, "get", Args::new([text("error_preview")]))
                            .await?;
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            text("")
                        }
                    },
                    "strip",
                    Args::default(),
                )
                .await?;
            let tool = {
                let first_6 = world.call(&info, "get", Args::new([text("tool")])).await?;
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    text("patch")
                }
            };
            world
                .call(
                    &lines,
                    "append",
                    Args::new([call(
                        world,
                        "agent.turn_explainers:t",
                        Args::new([text("explainer.file_mutation.entry")])
                            .with("path", path.clone())
                            .with("tool", tool.clone())
                            .with("preview", {
                                let first_7 = preview.clone();
                                if world.is_true(&first_7).await? {
                                    first_7
                                } else {
                                    call(
                                        world,
                                        "agent.turn_explainers:t",
                                        Args::new([text("explainer.file_mutation.failed")]),
                                    )
                                    .await?
                                }
                            }),
                    )
                    .await?]),
                )
                .await?;
        }
        let remaining = op(
            world,
            Op::Sub,
            &call(world, "builtins:len", Args::new([failed.clone()])).await?,
            &call(world, "builtins:len", Args::new([shown_.clone()])).await?,
        )
        .await?;
        if ordered(world, &remaining, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([call(
                        world,
                        "agent.turn_explainers:t",
                        Args::new([text("explainer.shared.and_more")])
                            .with("count", remaining.clone()),
                    )
                    .await?]),
                )
                .await?;
        }
        world
            .call(
                &cls,
                "_neutralize_footer_paths",
                Args::new([world
                    .call(&text("\n"), "join", Args::new([lines.clone()]))
                    .await?]),
            )
            .await
    })
}

/// `agent.turn_explainers:TurnExplainersMixin._format_turn_completion_explanation`
fn turn_explainers_mixin_format_turn_completion_explanation(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let turn_exit_reason = locals.take("turn_exit_reason");
        let persistence_cause = locals.take("persistence_cause");
        let db_path = locals.take("db_path");
        let model = locals.take("model");
        let tools_may_have_run = locals.take("tools_may_have_run");
        if !world.is_true(&turn_exit_reason).await? {
            return Ok(text(""));
        }
        let reason = call(world, "builtins:str", Args::new([turn_exit_reason.clone()])).await?;
        if world
            .is_true(
                &world
                    .call(&reason, "startswith", Args::new([text("text_response")]))
                    .await?,
            )
            .await?
        {
            return Ok(text(""));
        }
        let mut key = world
            .call(
                &world
                    .look_up("agent.turn_explainers:_EXIT_REASON_EXPLANATIONS")
                    .await?,
                "get",
                Args::new([reason.clone()]),
            )
            .await?;
        if key.is_none() {
            let mut each_1 = Each::of(
                world,
                &world
                    .look_up("agent.turn_explainers:_EXIT_REASON_PREFIX_EXPLANATIONS")
                    .await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let [part_3, part_4] = unpack(world, &thing_2).await?;
                let prefix = part_3;
                let prefix_key = part_4;
                if world
                    .is_true(
                        &world
                            .call(&reason, "startswith", Args::new([prefix.clone()]))
                            .await?,
                    )
                    .await?
                {
                    key = prefix_key.clone();
                    break;
                }
            }
        }
        let mut body = Val::None;
        if !key.is_none() {
            body = call(
                world,
                "agent.turn_explainers:t",
                Args::new([key.clone()]).with("model", {
                    let first_5 = model.clone();
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        call(
                            world,
                            "agent.turn_explainers:t",
                            Args::new([text("explainer.shared.the_model")]),
                        )
                        .await?
                    }
                }),
            )
            .await?;
        } else if equal(world, &reason, &text("session_persistence_failed")).await? {
            let display_hermes_home = world
                .look_up("hermes_constants:display_hermes_home")
                .await?;
            let profile_cli_selector = world
                .look_up("hermes_constants:profile_cli_selector")
                .await?;
            let storage_recovery_docs_url = world
                .look_up("storage_user_copy:STORAGE_RECOVERY_DOCS_URL")
                .await?;
            let fill = {
                let new_6 = NewDict::default();
                new_6.put(
                    text("home"),
                    world
                        .call(&display_hermes_home, "__call__", Args::default())
                        .await?,
                );
                new_6.put(
                    text("profile_arg"),
                    world
                        .call(&profile_cli_selector, "__call__", Args::default())
                        .await?,
                );
                new_6.put(text("recovery_docs"), storage_recovery_docs_url.clone());
                new_6.put(text("db_path"), text(""));
                new_6.put(text("backups_dir"), text(""));
                new_6.done()
            };
            if contains(
                world,
                &Val::tuple([text("corrupt"), text("fts_index")]),
                &persistence_cause,
            )
            .await?
            {
                let get_default_hermes_root = world
                    .look_up("hermes_constants:get_default_hermes_root")
                    .await?;
                let profile_scope = world.look_up("persistence_assembly:profile_scope").await?;
                let store_location = world.look_up("persistence_assembly:store_location").await?;
                put_item(
                    world,
                    &fill,
                    &text("db_path"),
                    call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_7 = db_path.clone();
                            if world.is_true(&first_7).await? {
                                first_7
                            } else {
                                world
                                    .call(
                                        &store_location,
                                        "__call__",
                                        Args::new([world
                                            .call(&profile_scope, "__call__", Args::default())
                                            .await?]),
                                    )
                                    .await?
                            }
                        }]),
                    )
                    .await?,
                )
                .await?;
                put_item(
                    world,
                    &fill,
                    &text("backups_dir"),
                    call(
                        world,
                        "builtins:str",
                        Args::new([op(
                            world,
                            Op::Div,
                            &world
                                .call(&get_default_hermes_root, "__call__", Args::default())
                                .await?,
                            &text("backups"),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?;
            }
            body = world
                .call(
                    &text(" "),
                    "join",
                    Args::new([list({
                        let mut all_8 = Vec::new();
                        let mut each_9 = Each::of(
                            world,
                            &call(
                                world,
                                "agent.turn_explainers:_persistence_explanation_keys",
                                Args::new([persistence_cause.clone(), tools_may_have_run.clone()]),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_10) = each_9.next(world).await? {
                            let key_2 = thing_10;
                            all_8.push(
                                call(
                                    world,
                                    "agent.turn_explainers:t",
                                    Args::new([key_2.clone()]).all_named(&fill, world).await?,
                                )
                                .await?,
                            );
                        }
                        all_8
                    })]),
                )
                .await?;
        } else {
            body = Val::None;
        }
        Ok(if world.is_true(&body).await? {
            op(
                world,
                Op::Add,
                &call(
                    world,
                    "agent.turn_explainers:t",
                    Args::new([text("explainer.no_reply_prefix")]),
                )
                .await?,
                &body,
            )
            .await?
        } else {
            text("")
        })
    })
}

/// `agent.turn_explainers:_explainer_reasons`
fn explainer_reasons(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(Val::tuple({
            let mut all_1 = Vec::new();
            all_1.extend(
                world
                    .items(
                        &world
                            .look_up("agent.turn_explainers:_EXIT_REASON_EXPLANATIONS")
                            .await?,
                    )
                    .await?,
            );
            all_1.extend(world.items(&world.iterator(&list({ let mut all_2 = Vec::new();
let mut each_3 = Each::of(world, &world.look_up("agent.turn_explainers:_EXIT_REASON_PREFIX_EXPLANATIONS").await?).await?;
while let Some(thing_4) = each_3.next(world).await? {
let [part_5, part_6] = unpack(world, &thing_4).await?;
let prefix = part_5;
let _unused = part_6;
all_2.push(prefix.clone());
}
all_2 })).await?).await?);
            all_1.push(text("session_persistence_failed"));
            all_1
        }))
    })
}

/// `agent.turn_explainers:is_turn_explainer_reply`
fn is_turn_explainer_reply(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let reply = locals.take("reply");
        let turn_exit_reason = locals.take("turn_exit_reason");
        let model = locals.take("model");
        let formatter = locals.take("formatter");
        let text_ = if world
            .is_instance(&reply, &world.name("builtins:str")?)
            .await?
        {
            world.call(&reply, "strip", Args::default()).await?
        } else {
            text("")
        };
        if !world.is_true(&text_).await? {
            return Ok(Val::Bool(false));
        }
        let fmt = {
            let first_1 = formatter.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .get(
                        &world
                            .look_up("agent.turn_explainers:TurnExplainersMixin")
                            .await?,
                        "_format_turn_completion_explanation",
                    )
                    .await?
            }
        };
        let forms = call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(
                    world,
                    &if !model.is_none() {
                        Val::tuple([
                            {
                                let new_5 = NewDict::default();
                                new_5.put(text("model"), model.clone());
                                new_5.done()
                            },
                            NewDict::default().done(),
                        ])
                    } else {
                        Val::tuple([
                            {
                                let new_6 = NewDict::default();
                                new_6.put(
                                    text("model"),
                                    world.look_up("agent.turn_explainers:_MODEL_SLOT").await?,
                                );
                                new_6.done()
                            },
                            NewDict::default().done(),
                        ])
                    },
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let form = thing_4;
                    let mut each_7 = Each::of(
                        world,
                        &Val::tuple([NewDict::default().done(), {
                            let new_9 = NewDict::default();
                            new_9.put(text("tools_may_have_run"), Val::Bool(true));
                            new_9.done()
                        }]),
                    )
                    .await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let after_tools = thing_8;
                        all_2.push({
                            let new_10 = NewDict::default();
                            new_10.all(&form, world).await?;
                            new_10.all(&after_tools, world).await?;
                            new_10.done()
                        });
                    }
                }
                all_2
            })]),
        )
        .await?;
        let mut cause = Val::None;
        let mut kwargs = Val::None;
        let mut variant = Val::None;
        let mut head = Val::None;
        let mut _unused = Val::None;
        let mut tail = Val::None;
        let mut each_11 = Each::of(
            world,
            &if world.is_true(&turn_exit_reason).await? {
                Val::tuple([turn_exit_reason.clone()])
            } else {
                call(
                    world,
                    "agent.turn_explainers:_explainer_reasons",
                    Args::default(),
                )
                .await?
            },
        )
        .await?;
        while let Some(thing_12) = each_11.next(world).await? {
            let reason = thing_12;
            let mut each_13 = Each::of(
                world,
                &Val::tuple({
                    let mut all_15 = Vec::new();
                    all_15.push(Val::None);
                    all_15.extend(
                        world
                            .items(
                                &world
                                    .look_up("agent.turn_explainers:PERSISTENCE_ERROR_CAUSES")
                                    .await?,
                            )
                            .await?,
                    );
                    all_15
                }),
            )
            .await?;
            while let Some(thing_14) = each_13.next(world).await? {
                cause = thing_14;
                let mut each_16 = Each::of(world, &forms).await?;
                while let Some(thing_17) = each_16.next(world).await? {
                    kwargs = thing_17;
                    let mut done_18 = block(async {
                        let mut done_19 = block(async {
                            variant = world
                                .call(
                                    &fmt,
                                    "__call__",
                                    Args::new([reason.clone(), cause.clone()])
                                        .all_named(&kwargs, world)
                                        .await?,
                                )
                                .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                        if let Err(error_20) = &done_19 {
                            let error_20 = error_20.clone();
                            if takes(world, &error_20, &world.name("builtins:TypeError")?).await? {
                                done_19 = block(async {
                                    variant = world
                                        .call(&fmt, "__call__", Args::new([reason.clone()]))
                                        .await?;
                                    Ok(Flow::Next)
                                })
                                .await;
                            }
                        }
                        match done_19? {
                            Flow::Next => {}
                            flow @ Flow::Return(_) => return Ok(flow),
                            flow => return Ok(flow),
                        }
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_21) = &done_18 {
                        let error_21 = error_21.clone();
                        if takes(world, &error_21, &world.name("builtins:Exception")?).await? {
                            done_18 = block(async {
                                world
                                    .call(
                                        &call(
                                            world,
                                            "logging:getLogger",
                                            Args::new([text("agent.turn_explainers")]),
                                        )
                                        .await?,
                                        "debug",
                                        Args::new([
                                            text("explainer variant %r/%r failed to render"),
                                            reason.clone(),
                                            cause.clone(),
                                        ])
                                        .with("exc_info", error_21.clone()),
                                    )
                                    .await?;
                                return Ok(Flow::Continue);
                            })
                            .await;
                        }
                    }
                    match done_18? {
                        Flow::Next => {}
                        Flow::Return(value) => return Ok(value),
                        Flow::Break => break,
                        Flow::Continue => continue,
                    }
                    if !(world
                        .is_instance(&variant, &world.name("builtins:str")?)
                        .await?)
                        || !(world
                            .is_true(&world.call(&variant, "strip", Args::default()).await?)
                            .await?)
                    {
                        continue;
                    }
                    variant = world.call(&variant, "strip", Args::default()).await?;
                    if contains(
                        world,
                        &variant,
                        &world.look_up("agent.turn_explainers:_MODEL_SLOT").await?,
                    )
                    .await?
                    {
                        let [part_22, part_23, part_24] = unpack(
                            world,
                            &world
                                .call(
                                    &variant,
                                    "partition",
                                    Args::new([world
                                        .look_up("agent.turn_explainers:_MODEL_SLOT")
                                        .await?]),
                                )
                                .await?,
                        )
                        .await?;
                        head = part_22;
                        _unused = part_23;
                        tail = part_24;
                        if world
                            .is_true(
                                &world
                                    .call(&text_, "startswith", Args::new([head.clone()]))
                                    .await?,
                            )
                            .await?
                            && world
                                .is_true(
                                    &world
                                        .call(&text_, "endswith", Args::new([tail.clone()]))
                                        .await?,
                                )
                                .await?
                            && (ordered(
                                world,
                                &call(world, "builtins:len", Args::new([text_.clone()])).await?,
                                &op(
                                    world,
                                    Op::Add,
                                    &call(world, "builtins:len", Args::new([head.clone()])).await?,
                                    &call(world, "builtins:len", Args::new([tail.clone()])).await?,
                                )
                                .await?,
                                std::cmp::Ordering::is_gt,
                            )
                            .await?)
                        {
                            return Ok(Val::Bool(true));
                        }
                    } else if equal(world, &text_, &variant).await? {
                        return Ok(Val::Bool(true));
                    }
                }
            }
        }
        Ok(Val::Bool(false))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "agent.turn_explainers:empty_response_explanation",
        empty_response_explanation
    ),
    code!(
        "agent.turn_explainers:_persistence_explanation_keys",
        persistence_explanation_keys
    ),
    code!(
        "agent.turn_explainers:_file_mutation_identity",
        file_mutation_identity
    ),
    code!(
        "agent.turn_explainers:_file_stat_signature",
        file_stat_signature
    ),
    code!(
        "agent.turn_explainers:_display_flag_enabled",
        display_flag_enabled
    ),
    code!(
        "agent.turn_explainers:TurnExplainersMixin._record_file_mutation_result",
        turn_explainers_mixin_record_file_mutation_result
    ),
    code!(
        "agent.turn_explainers:TurnExplainersMixin._file_mutations_still_failed",
        turn_explainers_mixin_file_mutations_still_failed
    ),
    code!(
        "agent.turn_explainers:TurnExplainersMixin._file_mutation_verifier_enabled",
        turn_explainers_mixin_file_mutation_verifier_enabled
    ),
    code!(
        "agent.turn_explainers:TurnExplainersMixin._turn_completion_explainer_enabled",
        turn_explainers_mixin_turn_completion_explainer_enabled
    ),
    code!(
        "agent.turn_explainers:TurnExplainersMixin._neutralize_footer_paths",
        turn_explainers_mixin_neutralize_footer_paths
    ),
    code!(
        "agent.turn_explainers:TurnExplainersMixin._format_file_mutation_failure_footer",
        turn_explainers_mixin_format_file_mutation_failure_footer
    ),
    code!(
        "agent.turn_explainers:TurnExplainersMixin._format_turn_completion_explanation",
        turn_explainers_mixin_format_turn_completion_explanation
    ),
    code!(
        "agent.turn_explainers:_explainer_reasons",
        explainer_reasons
    ),
    code!(
        "agent.turn_explainers:is_turn_explainer_reply",
        is_turn_explainer_reply
    ),
];
