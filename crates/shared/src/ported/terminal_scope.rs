//! `terminal_backends.terminal_scope` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `terminal_backends.terminal_scope:bound_terminal_task`
fn bound_terminal_task(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &world
                    .look_up("terminal_backends.terminal_scope:_TERMINAL_TASK")
                    .await?,
                "get",
                Args::default(),
            )
            .await
    })
}

/// `terminal_backends.terminal_scope:bind_terminal_task`
fn bind_terminal_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task_id = locals.take("task_id");
        let token = world
            .call(
                &world
                    .look_up("terminal_backends.terminal_scope:_TERMINAL_TASK")
                    .await?,
                "set",
                Args::new([task_id.clone()]),
            )
            .await?;
        let done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            world
                .call(
                    &world
                        .look_up("terminal_backends.terminal_scope:_TERMINAL_TASK")
                        .await?,
                    "reset",
                    Args::new([token.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_2 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.terminal_scope:TerminalPolicyRefusal.__init__`
fn terminal_policy_refusal_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let reason = locals.take("reason");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("terminal_backends.terminal_scope:TerminalPolicyRefusal"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::default(),
            )
            .await?;
        world.set(&this, "reason", reason.clone()).await?;
        Ok(Val::None)
    })
}

/// `terminal_backends.terminal_scope:set_terminal_scope`
fn set_terminal_scope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mapping = locals.take("mapping");
        let profile_home = locals.take("profile_home");
        let scopeswitchrefused = world.look_up("hermes_scope:ScopeSwitchRefused").await?;
        let current_scope = world.look_up("hermes_scope:current_scope").await?;
        let push_state = world.look_up("hermes_scope:push_state").await?;
        let scope = world
            .call(&current_scope, "__call__", Args::default())
            .await?;
        if !scope.is_none() {
            let owns_bound_scope = world
                .look_up("agent.runtime_scope:owns_bound_scope")
                .await?;
            if mapping.is_none()
                || !(world
                    .is_true(
                        &world
                            .call(
                                &owns_bound_scope,
                                "__call__",
                                Args::new([profile_home.clone()]),
                            )
                            .await?,
                    )
                    .await?)
            {
                return Err(raised(
                    world,
                    &world
                        .call(
                            &scopeswitchrefused,
                            "__call__",
                            Args::new([op(
                                world,
                                Op::Add,
                                &{
                                    let mut shown_1 = String::new();
                                    shown_1.push_str("set_terminal_scope inside scope (tenant=");
                                    shown_1 +=
                                        &shown(world, &world.get(&scope, "tenant").await?, 'r', "")
                                            .await?;
                                    shown_1.push_str(", agent=");
                                    shown_1 +=
                                        &shown(world, &world.get(&scope, "agent").await?, 'r', "")
                                            .await?;
                                    shown_1.push_str(
                                        ") needs a policy owned by that agent, got profile_home=",
                                    );
                                    shown_1 += &shown(world, &profile_home, 'r', "").await?;
                                    Val::from(shown_1)
                                },
                                &if mapping.is_none() {
                                    text(" and no policy")
                                } else {
                                    text("")
                                },
                            )
                            .await?]),
                        )
                        .await?,
                )
                .await);
            }
        }
        world
            .call(
                &push_state,
                "__call__",
                Args::default().with("terminal", mapping.clone()),
            )
            .await
    })
}

/// `terminal_backends.terminal_scope:reset_terminal_scope`
fn reset_terminal_scope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.take("token");
        world.call(&token, "reset", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `terminal_backends.terminal_scope:DeferredTerminalPolicy.__init__`
fn deferred_terminal_policy_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let build = locals.take("build");
        let [part_1, part_2, part_3] = unpack(
            world,
            &Val::tuple([
                build.clone(),
                call(world, "threading:Lock", Args::default()).await?,
                Val::None,
            ]),
        )
        .await?;
        world.set(&this, "_build", part_1).await?;
        world.set(&this, "_lock", part_2).await?;
        world.set(&this, "_value", part_3).await?;
        Ok(Val::None)
    })
}

/// `terminal_backends.terminal_scope:DeferredTerminalPolicy.resolve`
fn deferred_terminal_policy_resolve(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world.get(&this, "_value").await?.is_none() {
                world
                    .set(
                        &this,
                        "_value",
                        world.call(&this, "_build", Args::default()).await?,
                    )
                    .await?;
            }
            return Ok(Flow::Return(world.get(&this, "_value").await?));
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

/// `terminal_backends.terminal_scope:get_terminal_scope`
fn get_terminal_scope(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current_state = world.look_up("hermes_scope:current_state").await?;
        let policy = world
            .get(
                &world
                    .call(&current_state, "__call__", Args::default())
                    .await?,
                "terminal",
            )
            .await?;
        Ok(
            if world
                .is_instance(
                    &policy,
                    &world
                        .look_up("terminal_backends.terminal_scope:DeferredTerminalPolicy")
                        .await?,
                )
                .await?
            {
                world.call(&policy, "resolve", Args::default()).await?
            } else {
                policy.clone()
            },
        )
    })
}

/// `terminal_backends.terminal_scope:enforce_no_refusal`
fn enforce_no_refusal(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope = call(
            world,
            "terminal_backends.terminal_scope:get_terminal_scope",
            Args::default(),
        )
        .await?;
        if world
            .is_instance(
                &scope,
                &world
                    .look_up("terminal_backends.terminal_scope:TerminalPolicyRefusal")
                    .await?,
            )
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "terminal_backends.terminal_scope:TerminalPolicyUnavailable",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("terminal policy unavailable for this profile: ");
                        shown_1 +=
                            &shown(world, &world.get(&scope, "reason").await?, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.terminal_scope:terminal_env`
fn terminal_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let default = locals.take("default");
        let scope = call(
            world,
            "terminal_backends.terminal_scope:get_terminal_scope",
            Args::default(),
        )
        .await?;
        if scope.is_none() {
            return call(
                world,
                "os:environ.get",
                Args::new([name.clone(), default.clone()]),
            )
            .await;
        }
        call(
            world,
            "terminal_backends.terminal_scope:enforce_no_refusal",
            Args::default(),
        )
        .await?;
        let value = world.call(&scope, "get", Args::new([name.clone()])).await?;
        Ok(if value.is_none() {
            default.clone()
        } else {
            call(world, "builtins:str", Args::new([value.clone()])).await?
        })
    })
}

/// `terminal_backends.terminal_scope:_apply_terminal_mapping`
fn apply_terminal_mapping(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope = locals.take("scope");
        let mapping = locals.take("mapping");
        let normalized = call(
            world,
            "terminal_backends.terminal_scope:normalize_terminal_mapping",
            Args::new([mapping.clone()]),
        )
        .await?;
        let mut each_1 = Each::of(
            world,
            &world.call(&normalized, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let cfg_key = part_3;
            let value = part_4;
            if !(world
                .is_true(
                    &call(
                        world,
                        "terminal_backends.terminal_scope:terminal_config_value_is_bridgeable",
                        Args::new([cfg_key.clone(), value.clone()]),
                    )
                    .await?,
                )
                .await?)
            {
                continue;
            }
            let new_5 = call(
                world,
                "terminal_backends.terminal_scope:terminal_env_value",
                Args::new([value.clone()]),
            )
            .await?;
            put_item(
                world,
                &scope,
                &item(
                    world,
                    &world
                        .look_up("terminal_backends.terminal_scope:TERMINAL_CONFIG_ENV_MAP")
                        .await?,
                    &cfg_key,
                )
                .await?,
                new_5,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.terminal_scope:_code_default_terminal_scope`
fn code_default_terminal_scope(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let default_config = world
            .look_up("hermes_cli.config_defaults:DEFAULT_CONFIG")
            .await?;
        let scope = NewDict::default().done();
        call(
            world,
            "terminal_backends.terminal_scope:_apply_terminal_mapping",
            Args::new([scope.clone(), {
                let new_1 = NewDict::default();
                new_1
                    .all(
                        &world
                            .look_up("terminal_backends.terminal_scope:_TOOL_LEVEL_DEFAULTS")
                            .await?,
                        world,
                    )
                    .await?;
                new_1
                    .all(
                        &{
                            let first_2 = world
                                .call(&default_config, "get", Args::new([text("terminal")]))
                                .await?;
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                NewDict::default().done()
                            }
                        },
                        world,
                    )
                    .await?;
                new_1.done()
            }]),
        )
        .await?;
        Ok(scope.clone())
    })
}

/// `terminal_backends.terminal_scope:default_terminal_scope`
fn default_terminal_scope(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let managed_scope = world.look_up("hermes_cli.managed_scope").await?;
        let scope = call(
            world,
            "terminal_backends.terminal_scope:_code_default_terminal_scope",
            Args::default(),
        )
        .await?;
        let managed_terminal = world
            .call(
                &world
                    .call(
                        &managed_scope,
                        "apply_managed_overlay",
                        Args::new([NewDict::default().done()]),
                    )
                    .await?,
                "get",
                Args::new([text("terminal")]),
            )
            .await?;
        if world
            .is_instance(&managed_terminal, &world.name("builtins:dict")?)
            .await?
        {
            call(
                world,
                "terminal_backends.terminal_scope:_apply_terminal_mapping",
                Args::new([scope.clone(), managed_terminal.clone()]),
            )
            .await?;
            if !world
                .call(&managed_terminal, "get", Args::new([text("docker_image")]))
                .await?
                .is_none()
            {
                put_item(
                    world,
                    &scope,
                    &text("TERMINAL_DOCKER_IMAGE_PINNED"),
                    text("1"),
                )
                .await?;
            }
        }
        Ok(scope.clone())
    })
}

/// `terminal_backends.terminal_scope:build_profile_terminal_scope`
fn build_profile_terminal_scope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hermes_home = locals.take("hermes_home");
        let env_overlay = locals.take("env_overlay");
        let managed_scope = world.look_up("hermes_cli.managed_scope").await?;
        let deep_merge = world.look_up("hermes_cli.config:_deep_merge").await?;
        let config_exists = world
            .look_up("hermes_cli.config_backend:config_exists")
            .await?;
        let home = call(
            world,
            "terminal_backends.terminal_scope:Path",
            Args::new([hermes_home.clone()]),
        )
        .await?;
        let scope = call(
            world,
            "terminal_backends.terminal_scope:_code_default_terminal_scope",
            Args::default(),
        )
        .await?;
        let default_image = world
            .call(&scope, "get", Args::new([text("TERMINAL_DOCKER_IMAGE")]))
            .await?;
        let env_path = op(world, Op::Div, &home, &text(".env")).await?;
        let mut exc = Val::None;
        let mut image_pinned = Val::None;
        if world
            .is_true(&world.call(&env_path, "exists", Args::default()).await?)
            .await?
        {
            let mut done_1 = block(async {
                world.call(&env_path, "read_bytes", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_2.clone());
                    done_1 = block(async {
                        if !(world
                            .is_instance(&exc, &world.name("builtins:PermissionError")?)
                            .await?)
                            || (world
                                .call(&managed_scope, "pinned_terminal_backend", Args::default())
                                .await?
                                .is_none())
                        {
                            return Err(raised_from(
                                world,
                                &call(
                                    world,
                                    "terminal_backends.terminal_scope:TerminalPolicyUnavailable",
                                    Args::new([{
                                        let mut shown_3 = String::new();
                                        shown_3.push_str("cannot read ");
                                        shown_3 += &shown(world, &env_path, ' ', "").await?;
                                        shown_3.push_str(": ");
                                        shown_3 += &shown(world, &exc, ' ', "").await?;
                                        Val::from(shown_3)
                                    }]),
                                )
                                .await?,
                                &exc,
                            )
                            .await);
                        }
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
            let dotenv = world
                .call(
                    &world
                        .look_up("terminal_backends.terminal_scope:profile_env")
                        .await?,
                    "load_env_file",
                    Args::new([env_path.clone()]),
                )
                .await?;
            world
                .call(
                    &scope,
                    "update",
                    Args::new([list({
                        let mut all_4 = Vec::new();
                        let mut each_5 =
                            Each::of(world, &world.call(&dotenv, "items", Args::default()).await?)
                                .await?;
                        while let Some(thing_6) = each_5.next(world).await? {
                            let [part_7, part_8] = unpack(world, &thing_6).await?;
                            let k = part_7;
                            let v = part_8;
                            if !(world
                                .is_true(
                                    &world
                                        .call(&k, "startswith", Args::new([text("TERMINAL_")]))
                                        .await?,
                                )
                                .await?)
                            {
                                continue;
                            }
                            all_4.push(Val::tuple([
                                k.clone(),
                                call(world, "builtins:str", Args::new([v.clone()])).await?,
                            ]));
                        }
                        all_4
                    })]),
                )
                .await?;
            image_pinned =
                Val::Bool(contains(world, &dotenv, &text("TERMINAL_DOCKER_IMAGE")).await?);
        } else {
            image_pinned = Val::Bool(false);
        }
        if world.is_true(&env_overlay).await? {
            world
                .call(
                    &scope,
                    "update",
                    Args::new([list({
                        let mut all_9 = Vec::new();
                        let mut each_10 = Each::of(
                            world,
                            &world.call(&env_overlay, "items", Args::default()).await?,
                        )
                        .await?;
                        while let Some(thing_11) = each_10.next(world).await? {
                            let [part_12, part_13] = unpack(world, &thing_11).await?;
                            let k = part_12;
                            let v = part_13;
                            if !(world
                                .is_true(
                                    &world
                                        .call(&k, "startswith", Args::new([text("TERMINAL_")]))
                                        .await?,
                                )
                                .await?
                                && (!equal(world, &k, &text("TERMINAL_DOCKER_IMAGE_PINNED"))
                                    .await?))
                            {
                                continue;
                            }
                            all_9.push(Val::tuple([
                                k.clone(),
                                call(world, "builtins:str", Args::new([v.clone()])).await?,
                            ]));
                        }
                        all_9
                    })]),
                )
                .await?;
            if !contains(
                world,
                &Val::tuple([Val::None, default_image.clone()]),
                &world
                    .call(
                        &env_overlay,
                        "get",
                        Args::new([text("TERMINAL_DOCKER_IMAGE")]),
                    )
                    .await?,
            )
            .await?
            {
                image_pinned = Val::Bool(true);
            }
        }
        let config_path = op(world, Op::Div, &home, &text("config.yaml")).await?;
        let mut has_config = Val::None;
        let mut done_14 = block(async {
            has_config = world
                .call(&config_exists, "__call__", Args::new([config_path.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_15) = &done_14 {
            let error_15 = error_15.clone();
            if takes(world, &error_15, &world.name("builtins:Exception")?).await? {
                exc = Val::from(error_15.clone());
                done_14 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "terminal_backends.terminal_scope:TerminalPolicyUnavailable",
                            Args::new([{
                                let mut shown_16 = String::new();
                                shown_16.push_str("cannot resolve terminal config in ");
                                shown_16 += &shown(world, &home, ' ', "").await?;
                                shown_16.push_str(": ");
                                shown_16 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_16)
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
        match done_14? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut raw_terminal = Val::None;
        if world.is_true(&has_config).await? {
            let read_config_doc_readonly = world
                .look_up("hermes_cli.config_backend:read_config_doc_readonly")
                .await?;
            let mut raw = Val::None;
            let mut done_17 = block(async {
                raw = world
                    .call(
                        &read_config_doc_readonly,
                        "__call__",
                        Args::new([config_path.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_18) = &done_17 {
                let error_18 = error_18.clone();
                if takes(world, &error_18, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_18.clone());
                    done_17 = block(async {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "terminal_backends.terminal_scope:TerminalPolicyUnavailable",
                                Args::new([{
                                    let mut shown_19 = String::new();
                                    shown_19.push_str("cannot parse ");
                                    shown_19 += &shown(world, &config_path, ' ', "").await?;
                                    shown_19.push_str(": ");
                                    shown_19 += &shown(world, &exc, ' ', "").await?;
                                    Val::from(shown_19)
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
            match done_17? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            if world.is_true(&raw).await?
                && !(world
                    .is_instance(&raw, &world.name("builtins:dict")?)
                    .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "terminal_backends.terminal_scope:TerminalPolicyUnavailable",
                        Args::new([{
                            let mut shown_20 = String::new();
                            shown_20.push_str("cannot parse ");
                            shown_20 += &shown(world, &config_path, ' ', "").await?;
                            shown_20.push_str(": top-level YAML is not a mapping");
                            Val::from(shown_20)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            raw_terminal = if world
                .is_instance(&raw, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(&raw, "get", Args::new([text("terminal")]))
                    .await?
            } else {
                Val::None
            };
            if world
                .is_instance(&raw_terminal, &world.name("builtins:dict")?)
                .await?
            {
                call(
                    world,
                    "terminal_backends.terminal_scope:_apply_terminal_mapping",
                    Args::new([scope.clone(), raw_terminal.clone()]),
                )
                .await?;
                image_pinned = {
                    let first_21 = image_pinned.clone();
                    if world.is_true(&first_21).await? {
                        first_21
                    } else {
                        Val::Bool(
                            !world
                                .call(&raw_terminal, "get", Args::new([text("docker_image")]))
                                .await?
                                .is_none(),
                        )
                    }
                };
            }
        }
        let managed_terminal = world
            .call(
                &world
                    .call(
                        &managed_scope,
                        "apply_managed_overlay",
                        Args::new([NewDict::default().done()]),
                    )
                    .await?,
                "get",
                Args::new([text("terminal")]),
            )
            .await?;
        if world
            .is_instance(&managed_terminal, &world.name("builtins:dict")?)
            .await?
        {
            call(
                world,
                "terminal_backends.terminal_scope:_apply_terminal_mapping",
                Args::new([
                    scope.clone(),
                    world
                        .call(
                            &deep_merge,
                            "__call__",
                            Args::new([
                                if world
                                    .is_instance(&raw_terminal, &world.name("builtins:dict")?)
                                    .await?
                                {
                                    raw_terminal.clone()
                                } else {
                                    NewDict::default().done()
                                },
                                managed_terminal.clone(),
                            ]),
                        )
                        .await?,
                ]),
            )
            .await?;
            image_pinned = {
                let first_22 = image_pinned.clone();
                if world.is_true(&first_22).await? {
                    first_22
                } else {
                    Val::Bool(
                        !world
                            .call(&managed_terminal, "get", Args::new([text("docker_image")]))
                            .await?
                            .is_none(),
                    )
                }
            };
        }
        put_item(
            world,
            &scope,
            &text("TERMINAL_DOCKER_IMAGE_PINNED"),
            if world.is_true(&image_pinned).await? {
                text("1")
            } else {
                text("0")
            },
        )
        .await?;
        call(
            world,
            "terminal_backends.terminal_scope:_resolve_scope_cwd_placeholder",
            Args::new([scope.clone()]),
        )
        .await?;
        Ok(scope.clone())
    })
}

/// `terminal_backends.terminal_scope:_resolve_scope_cwd_placeholder`
fn resolve_scope_cwd_placeholder(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope = locals.take("scope");
        if world
            .is_true(
                &world
                    .call(&scope, "get", Args::new([text("TERMINAL_CWD")]))
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let resolve_placeholder_terminal_cwd = world
            .look_up("gateway.cwd_placeholder:resolve_placeholder_terminal_cwd")
            .await?;
        let resolved = world.call(&resolve_placeholder_terminal_cwd, "__call__", Args::default().with("configured_cwd", text("")).with("terminal_backend", world.call(&scope, "get", Args::new([text("TERMINAL_ENV"), text("")])).await?).with("messaging_cwd", Val::None).with("docker_mount_cwd_to_workspace", Val::Bool(contains(world, &set(world, vec![text("true"), text("1"), text("yes")]).await?, &world.call(&world.call(&world.call(&scope, "get", Args::new([text("TERMINAL_DOCKER_MOUNT_CWD_TO_WORKSPACE"), text("false")])).await?, "strip", Args::default()).await?, "lower", Args::default()).await?).await?)).with("home_fallback", call(world, "builtins:str", Args::new([world.call(&world.look_up("terminal_backends.terminal_scope:Path").await?, "home", Args::default()).await?])).await?)).await?;
        if world.is_true(&resolved).await? {
            put_item(world, &scope, &text("TERMINAL_CWD"), resolved.clone()).await?;
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.terminal_scope:prepare_profile_terminal_scope`
fn prepare_profile_terminal_scope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hermes_home = locals.take("hermes_home");
        let env_overlay = locals.take("env_overlay");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "terminal_backends.terminal_scope:build_profile_terminal_scope",
                    Args::new([hermes_home.clone()]).with("env_overlay", env_overlay.clone()),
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
                &world
                    .look_up("terminal_backends.terminal_scope:TerminalPolicyUnavailable")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("terminal_backends.terminal_scope:logger")
                                .await?,
                            "warning",
                            Args::new([text("terminal policy unavailable: %s"), exc.clone()]),
                        )
                        .await?;
                    return Ok(Flow::Return(
                        call(
                            world,
                            "terminal_backends.terminal_scope:TerminalPolicyRefusal",
                            Args::new([
                                call(world, "builtins:str", Args::new([exc.clone()])).await?
                            ]),
                        )
                        .await?,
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

/// `terminal_backends.terminal_scope:install_profile_terminal_scope`
fn install_profile_terminal_scope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hermes_home = locals.take("hermes_home");
        let env_overlay = locals.take("env_overlay");
        let current_scope = world.look_up("hermes_scope:current_scope").await?;
        let push_state = world.look_up("hermes_scope:push_state").await?;
        if !world
            .call(&current_scope, "__call__", Args::default())
            .await?
            .is_none()
        {
            let legacy_switch = world.look_up("agent.runtime_scope:legacy_switch").await?;
            let switched = world
                .call(
                    &legacy_switch,
                    "__call__",
                    Args::new([hermes_home.clone()]).with("env_overlay", env_overlay.clone()),
                )
                .await?;
            if !switched.is_none() {
                return Ok(switched.clone());
            }
        }
        world
            .call(
                &push_state,
                "__call__",
                Args::default().with(
                    "terminal",
                    call(
                        world,
                        "terminal_backends.terminal_scope:prepare_profile_terminal_scope",
                        Args::new([hermes_home.clone()]).with("env_overlay", env_overlay.clone()),
                    )
                    .await?,
                ),
            )
            .await
    })
}

/// `terminal_backends.terminal_scope:install_and_reset_profile_terminal_scope`
fn install_and_reset_profile_terminal_scope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hermes_home = locals.take("hermes_home");
        let prepared = locals.take("prepared");
        let token = if !prepared.is_none() {
            call(
                world,
                "terminal_backends.terminal_scope:set_terminal_scope",
                Args::new([prepared.clone()]).with("profile_home", hermes_home.clone()),
            )
            .await?
        } else {
            call(
                world,
                "terminal_backends.terminal_scope:install_profile_terminal_scope",
                Args::new([hermes_home.clone()]),
            )
            .await?
        };
        let done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            call(
                world,
                "terminal_backends.terminal_scope:reset_terminal_scope",
                Args::new([token.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_2 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "terminal_backends.terminal_scope:bound_terminal_task",
        bound_terminal_task
    ),
    code!(
        "terminal_backends.terminal_scope:bind_terminal_task",
        bind_terminal_task
    ),
    code!(
        "terminal_backends.terminal_scope:TerminalPolicyRefusal.__init__",
        terminal_policy_refusal_init
    ),
    code!(
        "terminal_backends.terminal_scope:set_terminal_scope",
        set_terminal_scope
    ),
    code!(
        "terminal_backends.terminal_scope:reset_terminal_scope",
        reset_terminal_scope
    ),
    code!(
        "terminal_backends.terminal_scope:DeferredTerminalPolicy.__init__",
        deferred_terminal_policy_init
    ),
    code!(
        "terminal_backends.terminal_scope:DeferredTerminalPolicy.resolve",
        deferred_terminal_policy_resolve
    ),
    code!(
        "terminal_backends.terminal_scope:get_terminal_scope",
        get_terminal_scope
    ),
    code!(
        "terminal_backends.terminal_scope:enforce_no_refusal",
        enforce_no_refusal
    ),
    code!(
        "terminal_backends.terminal_scope:terminal_env",
        terminal_env
    ),
    code!(
        "terminal_backends.terminal_scope:_apply_terminal_mapping",
        apply_terminal_mapping
    ),
    code!(
        "terminal_backends.terminal_scope:_code_default_terminal_scope",
        code_default_terminal_scope
    ),
    code!(
        "terminal_backends.terminal_scope:default_terminal_scope",
        default_terminal_scope
    ),
    code!(
        "terminal_backends.terminal_scope:build_profile_terminal_scope",
        build_profile_terminal_scope
    ),
    code!(
        "terminal_backends.terminal_scope:_resolve_scope_cwd_placeholder",
        resolve_scope_cwd_placeholder
    ),
    code!(
        "terminal_backends.terminal_scope:prepare_profile_terminal_scope",
        prepare_profile_terminal_scope
    ),
    code!(
        "terminal_backends.terminal_scope:install_profile_terminal_scope",
        install_profile_terminal_scope
    ),
    code!(
        "terminal_backends.terminal_scope:install_and_reset_profile_terminal_scope",
        install_and_reset_profile_terminal_scope
    ),
];
