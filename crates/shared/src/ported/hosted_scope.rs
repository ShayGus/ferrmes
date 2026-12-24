//! `terminal_backends.hosted_scope` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `terminal_backends.hosted_scope:SandboxIdentity.key`
fn sandbox_identity_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("sandbox:");
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "terminal_backends.hosted_scope:quote",
                    Args::new([world.get(&this, "tenant").await?]).with("safe", text("")),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("/");
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "terminal_backends.hosted_scope:quote",
                    Args::new([world.get(&this, "agent").await?]).with("safe", text("")),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        })
    })
}

/// `terminal_backends.hosted_scope:hosted_scope`
fn hosted_scope(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope = call(
            world,
            "terminal_backends.hosted_scope:current_scope",
            Args::default(),
        )
        .await?;
        Ok(
            if !scope.is_none() && !(world.is_true(&world.get(&scope, "is_local").await?).await?) {
                scope.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `terminal_backends.hosted_scope:sandbox_identity`
fn sandbox_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope = locals.take("scope");
        call(
            world,
            "terminal_backends.hosted_scope:SandboxIdentity",
            Args::new([
                world.get(&scope, "tenant").await?,
                world.get(&scope, "agent").await?,
            ]),
        )
        .await
    })
}

/// `terminal_backends.hosted_scope:current_sandbox_key`
fn current_sandbox_key(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope = call(
            world,
            "terminal_backends.hosted_scope:hosted_scope",
            Args::default(),
        )
        .await?;
        Ok(if !scope.is_none() {
            world
                .get(
                    &call(
                        world,
                        "terminal_backends.hosted_scope:sandbox_identity",
                        Args::new([scope.clone()]),
                    )
                    .await?,
                    "key",
                )
                .await?
        } else {
            text("")
        })
    })
}

/// `terminal_backends.hosted_scope:sandbox_visible`
fn sandbox_visible(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sandbox_key = locals.take("sandbox_key");
        Ok(Val::Bool(
            equal(
                world,
                &sandbox_key,
                &call(
                    world,
                    "terminal_backends.hosted_scope:current_sandbox_key",
                    Args::default(),
                )
                .await?,
            )
            .await?,
        ))
    })
}

/// `terminal_backends.hosted_scope:sandbox_lexical_path`
fn sandbox_lexical_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        if call(
            world,
            "terminal_backends.hosted_scope:hosted_scope",
            Args::default(),
        )
        .await?
        .is_none()
        {
            return Ok(Val::None);
        }
        call(
            world,
            "posixpath:normpath",
            Args::new([{
                let first_1 = call(world, "os:fspath", Args::new([path.clone()])).await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text(".")
                }
            }]),
        )
        .await
    })
}

/// `terminal_backends.hosted_scope:producer_fields`
fn producer_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sandbox_key = locals.take("sandbox_key");
        Ok(if world.is_true(&sandbox_key).await? {
            {
                let new_1 = NewDict::default();
                new_1.put(text("sandbox_key"), sandbox_key.clone());
                new_1.done()
            }
        } else {
            NewDict::default().done()
        })
    })
}

/// `terminal_backends.hosted_scope:event_visible`
fn event_visible(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        call(
            world,
            "terminal_backends.hosted_scope:sandbox_visible",
            Args::new([call(
                world,
                "builtins:str",
                Args::new([{
                    let first_1 = world
                        .call(&event, "get", Args::new([text("sandbox_key")]))
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                }]),
            )
            .await?]),
        )
        .await
    })
}

/// `terminal_backends.hosted_scope:require_identity`
fn require_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let identity = locals.take("identity");
        let what = locals.take("what");
        let scope = call(
            world,
            "terminal_backends.hosted_scope:hosted_scope",
            Args::default(),
        )
        .await?;
        if scope.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "terminal_backends.hosted_scope:CrossAgentHandleRefused",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1 += &shown(world, &what, ' ', "").await?;
                        shown_1.push_str(" on a hosted sandbox needs a hosted scope bound");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if !equal(
            world,
            &call(
                world,
                "terminal_backends.hosted_scope:sandbox_identity",
                Args::new([scope.clone()]),
            )
            .await?,
            &identity,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "terminal_backends.hosted_scope:CrossAgentHandleRefused",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2 += &shown(world, &what, ' ', "").await?;
                        shown_2.push_str(" names another agent's sandbox; refused");
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(scope.clone())
    })
}

/// `terminal_backends.hosted_scope:admit_env`
fn admit_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let scope = call(
            world,
            "terminal_backends.hosted_scope:hosted_scope",
            Args::default(),
        )
        .await?;
        if env.is_none() || scope.is_none() {
            return Ok(env.clone());
        }
        if !(world
            .is_instance(
                &env,
                &world
                    .look_up("terminal_backends.hosted_scope:ScopedEnvironment")
                    .await?,
            )
            .await?)
            || (!equal(
                world,
                &world.get(&env, "sandbox").await?,
                &call(
                    world,
                    "terminal_backends.hosted_scope:sandbox_identity",
                    Args::new([scope.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(world, &call(world, "terminal_backends.hosted_scope:CrossAgentHandleRefused", Args::new([text("a cached environment that is not this agent's sandbox was reached; refused")])).await?).await);
        }
        Ok(env.clone())
    })
}

/// `terminal_backends.hosted_scope:create_hosted_environment`
fn create_hosted_environment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env_type = locals.take("env_type");
        let provider = locals.take("provider");
        let kwargs = locals.take("kwargs");
        let scope = call(
            world,
            "terminal_backends.hosted_scope:hosted_scope",
            Args::default(),
        )
        .await?;
        if scope.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "terminal_backends.hosted_scope:CrossAgentHandleRefused",
                    Args::new([text(
                        "a hosted sandbox can only be created inside a hosted scope",
                    )]),
                )
                .await?,
            )
            .await);
        }
        if provider.is_none()
            || (!matches!(
                call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        provider.clone(),
                        text("serves_hosted_scopes"),
                        Val::Bool(false)
                    ])
                )
                .await?,
                Val::Bool(true)
            ))
        {
            return Err(raised(world, &call(world, "terminal_backends.hosted_scope:HostedSandboxRequired", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("terminal.backend ");
shown_1 += &shown(world, &env_type, 'r', "").await?;
shown_1.push_str(" cannot serve a hosted scope: tools for a hosted agent run only in a remote sandbox backend that declares serves_hosted_scopes");
Val::from(shown_1) }])).await?).await);
        }
        let identity = call(
            world,
            "terminal_backends.hosted_scope:sandbox_identity",
            Args::new([scope.clone()]),
        )
        .await?;
        put_item(
            world,
            &kwargs,
            &text("task_id"),
            world.get(&identity, "key").await?,
        )
        .await?;
        let inner = world
            .call(
                &provider,
                "create_environment",
                Args::default()
                    .with("scope", scope.clone())
                    .with("sandbox", identity.clone())
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await?;
        call(
            world,
            "terminal_backends.hosted_scope:require_hosted_interface",
            Args::new([inner.clone(), env_type.clone()]),
        )
        .await?;
        call(
            world,
            "terminal_backends.hosted_scope:ScopedEnvironment",
            Args::new([inner.clone(), identity.clone()]).with("owner", scope.clone()),
        )
        .await
    })
}

/// `terminal_backends.hosted_scope:accepts_scope`
fn accepts_scope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let method = locals.take("method");
        let mut params = Val::None;
        let mut done_1 = block(async {
            params = world
                .call(
                    &world
                        .get(
                            &call(world, "inspect:signature", Args::new([method.clone()])).await?,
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
            let mut each_5 = Each::of(world, &params).await?;
            'search_4: while let Some(thing_6) = each_5.next(world).await? {
                let p = thing_6;
                if ((equal(world, &world.get(&p, "name").await?, &text("scope")).await?)
                    && (!is_same(
                        &world.get(&p, "kind").await?,
                        &world.get(&p, "POSITIONAL_ONLY").await?,
                    )))
                    || (is_same(
                        &world.get(&p, "kind").await?,
                        &world.get(&p, "VAR_KEYWORD").await?,
                    ))
                {
                    found_3 = true;
                    break 'search_4;
                }
            }
            found_3
        }))
    })
}

/// `terminal_backends.hosted_scope:require_hosted_interface`
fn require_hosted_interface(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let inner = locals.take("inner");
        let env_type = locals.take("env_type");
        let missing = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .look_up("terminal_backends.hosted_scope:REQUIRED_OPERATIONS")
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let op_ = thing_3;
                if !(!(world
                    .is_true(
                        &call(
                            world,
                            "builtins:callable",
                            Args::new([call(
                                world,
                                "builtins:getattr",
                                Args::new([inner.clone(), op_.clone(), Val::None]),
                            )
                            .await?]),
                        )
                        .await?,
                    )
                    .await?))
                {
                    continue;
                }
                all_1.push(op_.clone());
            }
            all_1
        });
        let blind = list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(
                world,
                &Val::tuple({
                    let mut all_7 = Vec::new();
                    all_7.extend(
                        world
                            .items(
                                &world
                                    .look_up("terminal_backends.hosted_scope:REQUIRED_OPERATIONS")
                                    .await?,
                            )
                            .await?,
                    );
                    all_7.extend(
                        world
                            .items(
                                &world
                                    .look_up("terminal_backends.hosted_scope:OPTIONAL_OPERATIONS")
                                    .await?,
                            )
                            .await?,
                    );
                    all_7
                }),
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let op_ = thing_6;
                if !((!contains(world, &missing, &op_).await?)
                    && world
                        .is_true(
                            &call(
                                world,
                                "builtins:callable",
                                Args::new([call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([inner.clone(), op_.clone(), Val::None]),
                                )
                                .await?]),
                            )
                            .await?,
                        )
                        .await?
                    && !(world
                        .is_true(
                            &call(
                                world,
                                "terminal_backends.hosted_scope:accepts_scope",
                                Args::new([call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([inner.clone(), op_.clone()]),
                                )
                                .await?]),
                            )
                            .await?,
                        )
                        .await?))
                {
                    continue;
                }
                all_4.push(op_.clone());
            }
            all_4
        });
        if world.is_true(&missing).await? || world.is_true(&blind).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "terminal_backends.hosted_scope:HostedSandboxRequired",
                    Args::new([op(
                        world,
                        Op::Add,
                        &{
                            let mut shown_8 = String::new();
                            shown_8.push_str("terminal.backend ");
                            shown_8 += &shown(world, &env_type, 'r', "").await?;
                            shown_8
                                .push_str(" does not implement the hosted operation interface: ");
                            Val::from(shown_8)
                        },
                        &world
                            .call(
                                &text("; "),
                                "join",
                                Args::new([call(
                                    world,
                                    "builtins:filter",
                                    Args::new([
                                        Val::None,
                                        Val::tuple([
                                            {
                                                let first_10 = missing.clone();
                                                if world.is_true(&first_10).await? {
                                                    {
                                                        let mut shown_9 = String::new();
                                                        shown_9.push_str("missing ");
                                                        shown_9 += &shown(
                                                            world,
                                                            &world
                                                                .call(
                                                                    &text(", "),
                                                                    "join",
                                                                    Args::new([missing.clone()]),
                                                                )
                                                                .await?,
                                                            ' ',
                                                            "",
                                                        )
                                                        .await?;
                                                        Val::from(shown_9)
                                                    }
                                                } else {
                                                    first_10
                                                }
                                            },
                                            {
                                                let first_12 = blind.clone();
                                                if world.is_true(&first_12).await? {
                                                    {
                                                        let mut shown_11 = String::new();
                                                        shown_11 += &shown(
                                                            world,
                                                            &world
                                                                .call(
                                                                    &text(", "),
                                                                    "join",
                                                                    Args::new([blind.clone()]),
                                                                )
                                                                .await?,
                                                            ' ',
                                                            "",
                                                        )
                                                        .await?;
                                                        shown_11.push_str(" must accept scope=");
                                                        Val::from(shown_11)
                                                    }
                                                } else {
                                                    first_12
                                                }
                                            },
                                        ]),
                                    ]),
                                )
                                .await?]),
                            )
                            .await?,
                    )
                    .await?]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.hosted_scope:ScopedEnvironment.__init__`
fn scoped_environment_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let inner = locals.take("inner");
        let identity = locals.take("identity");
        let owner = locals.take("owner");
        if !owner.is_none()
            && (!equal(
                world,
                &call(
                    world,
                    "terminal_backends.hosted_scope:sandbox_identity",
                    Args::new([owner.clone()]),
                )
                .await?,
                &identity,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "terminal_backends.hosted_scope:CrossAgentHandleRefused",
                    Args::new([text(
                        "a sandbox's owning scope must name that sandbox's agent",
                    )]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "builtins:object.__setattr__",
            Args::new([this.clone(), text("_inner"), inner.clone()]),
        )
        .await?;
        call(
            world,
            "builtins:object.__setattr__",
            Args::new([this.clone(), text("sandbox"), identity.clone()]),
        )
        .await?;
        call(
            world,
            "builtins:object.__setattr__",
            Args::new([this.clone(), text("owner"), owner.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `terminal_backends.hosted_scope:ScopedEnvironment.__getattr__`
fn scoped_environment_getattr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let value = call(
            world,
            "builtins:getattr",
            Args::new([world.get(&this, "_inner").await?, name.clone()]),
        )
        .await?;
        if !(world
            .is_true(&call(world, "builtins:callable", Args::new([value.clone()])).await?)
            .await?)
        {
            return Ok(value.clone());
        }
        Ok(
            if contains(
                world,
                &world
                    .look_up("terminal_backends.hosted_scope:_LIFECYCLE")
                    .await?,
                &name,
            )
            .await?
            {
                world
                    .call(
                        &this,
                        "_lifecycle",
                        Args::new([name.clone(), value.clone()]),
                    )
                    .await?
            } else {
                world
                    .call(&this, "_guarded", Args::new([name.clone(), value.clone()]))
                    .await?
            },
        )
    })
}

/// `terminal_backends.hosted_scope:ScopedEnvironment.__setattr__`
fn scoped_environment_setattr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let value = locals.take("value");
        call(
            world,
            "builtins:setattr",
            Args::new([
                world.get(&this, "_inner").await?,
                name.clone(),
                value.clone(),
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `terminal_backends.hosted_scope:ScopedEnvironment._guarded`
fn scoped_environment_guarded(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let name = locals.shared("name");
        let method = locals.shared("method");
        let call_ = world
            .call(
                &call(world, "functools:wraps", Args::new([method.get()])).await?,
                "__call__",
                Args::new([world.closure(
                    "terminal_backends.hosted_scope:ScopedEnvironment._guarded.<locals>.call",
                    &[],
                    scoped_environment_guarded_call,
                    vec![
                        Param {
                            name: "args",
                            kind: "*",
                            default: None,
                        },
                        Param {
                            name: "kwargs",
                            kind: "**",
                            default: None,
                        },
                    ],
                    &[("method", &method), ("name", &name), ("self", &this)],
                )]),
            )
            .await?;
        Ok(call_.clone())
    })
}

/// `terminal_backends.hosted_scope:ScopedEnvironment._guarded.<locals>.call`
fn scoped_environment_guarded_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        let method = locals.shared("method");
        let name = locals.shared("name");
        let this = locals.shared("self");
        let scope = call(
            world,
            "terminal_backends.hosted_scope:require_identity",
            Args::new([world.get(&this.get(), "sandbox").await?, name.get()]),
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "terminal_backends.hosted_scope:accepts_scope",
                    Args::new([method.get()]),
                )
                .await?,
            )
            .await?
        {
            put_item(world, &kwargs, &text("scope"), scope.clone()).await?;
        }
        world
            .call(
                &method.get(),
                "__call__",
                Args::default()
                    .all(&args_, world)
                    .await?
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await
    })
}

/// `terminal_backends.hosted_scope:ScopedEnvironment._lifecycle`
fn scoped_environment_lifecycle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let name = locals.shared("name");
        let method = locals.shared("method");
        let call_ = world
            .call(
                &call(world, "functools:wraps", Args::new([method.get()])).await?,
                "__call__",
                Args::new([world.closure(
                    "terminal_backends.hosted_scope:ScopedEnvironment._lifecycle.<locals>.call",
                    &[],
                    scoped_environment_lifecycle_call,
                    vec![
                        Param {
                            name: "args",
                            kind: "*",
                            default: None,
                        },
                        Param {
                            name: "kwargs",
                            kind: "**",
                            default: None,
                        },
                    ],
                    &[("method", &method), ("name", &name), ("self", &this)],
                )]),
            )
            .await?;
        Ok(call_.clone())
    })
}

/// `terminal_backends.hosted_scope:ScopedEnvironment._lifecycle.<locals>.call`
fn scoped_environment_lifecycle_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        let method = locals.shared("method");
        let name = locals.shared("name");
        let this = locals.shared("self");
        if !call(
            world,
            "terminal_backends.hosted_scope:hosted_scope",
            Args::default(),
        )
        .await?
        .is_none()
        {
            return world
                .call(
                    &world
                        .call(
                            &this.get(),
                            "_guarded",
                            Args::new([name.get(), method.get()]),
                        )
                        .await?,
                    "__call__",
                    Args::default()
                        .all(&args_, world)
                        .await?
                        .all_named(&kwargs, world)
                        .await?,
                )
                .await;
        }
        if world.get(&this.get(), "owner").await?.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "terminal_backends.hosted_scope:CrossAgentHandleRefused",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1 += &shown(world, &name.get(), ' ', "").await?;
                        shown_1.push_str(" on a hosted sandbox with no owning scope; refused");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let bind_state = world.look_up("agent.runtime_scope:bind_state").await?;
        let scope_2 = world
            .call(
                &bind_state,
                "__call__",
                Args::new([world.get(&this.get(), "owner").await?]),
            )
            .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .call(
                                &this.get(),
                                "_guarded",
                                Args::new([name.get(), method.get()]),
                            )
                            .await?,
                        "__call__",
                        Args::default()
                            .all(&args_, world)
                            .await?
                            .all_named(&kwargs, world)
                            .await?,
                    )
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.hosted_scope:ScopedEnvironment.start_process`
fn scoped_environment_start_process(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let argv = locals.take("argv");
        let child_env = locals.take("child_env");
        let scope = call(
            world,
            "terminal_backends.hosted_scope:require_identity",
            Args::new([world.get(&this, "sandbox").await?, text("start_process")]),
        )
        .await?;
        let stream = world
            .call(
                &world.get(&this, "_inner").await?,
                "start_process",
                Args::new([name.clone(), argv.clone()])
                    .with("child_env", child_env.clone())
                    .with("scope", scope.clone()),
            )
            .await?;
        world
            .call(
                &this,
                "_guard_stream",
                Args::new([stream.clone(), name.clone()]),
            )
            .await
    })
}

/// `terminal_backends.hosted_scope:ScopedEnvironment.attach_process`
fn scoped_environment_attach_process(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let ref_ = locals.take("ref");
        let name = world
            .call(
                &this,
                "_own_name",
                Args::new([ref_.clone(), text("attach_process")]),
            )
            .await?;
        let stream = world
            .call(
                &world.get(&this, "_inner").await?,
                "attach_process",
                Args::new([name.clone()]).with(
                    "scope",
                    call(
                        world,
                        "terminal_backends.hosted_scope:require_identity",
                        Args::new([world.get(&this, "sandbox").await?, text("attach_process")]),
                    )
                    .await?,
                ),
            )
            .await?;
        Ok(if stream.is_none() {
            Val::None
        } else {
            world
                .call(
                    &this,
                    "_guard_stream",
                    Args::new([stream.clone(), name.clone()]),
                )
                .await?
        })
    })
}

/// `terminal_backends.hosted_scope:ScopedEnvironment.stop_process`
fn scoped_environment_stop_process(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let ref_ = locals.take("ref");
        let name = world
            .call(
                &this,
                "_own_name",
                Args::new([ref_.clone(), text("stop_process")]),
            )
            .await?;
        world
            .call(
                &world.get(&this, "_inner").await?,
                "stop_process",
                Args::new([name.clone()]).with(
                    "scope",
                    call(
                        world,
                        "terminal_backends.hosted_scope:require_identity",
                        Args::new([world.get(&this, "sandbox").await?, text("stop_process")]),
                    )
                    .await?,
                ),
            )
            .await
    })
}

/// `terminal_backends.hosted_scope:ScopedEnvironment._guard_stream`
fn scoped_environment_guard_stream(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let stream = locals.take("stream");
        let name = locals.take("name");
        call(
            world,
            "terminal_backends.hosted_scope:ProcessStream",
            Args::new([
                call(
                    world,
                    "terminal_backends.hosted_scope:ProcessRef",
                    Args::new([world.get(&this, "sandbox.key").await?, name.clone()]),
                )
                .await?,
                call(
                    world,
                    "terminal_backends.hosted_scope:ScopedPipe",
                    Args::new([
                        world.get(&stream, "stdin").await?,
                        world.get(&this, "sandbox").await?,
                    ]),
                )
                .await?,
                call(
                    world,
                    "terminal_backends.hosted_scope:ScopedPipe",
                    Args::new([
                        world.get(&stream, "stdout").await?,
                        world.get(&this, "sandbox").await?,
                    ]),
                )
                .await?,
                call(
                    world,
                    "terminal_backends.hosted_scope:_scoped_call",
                    Args::new([
                        world.get(&stream, "poll").await?,
                        world.get(&this, "sandbox").await?,
                        text("poll"),
                    ]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `terminal_backends.hosted_scope:ScopedEnvironment._own_name`
fn scoped_environment_own_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let ref_ = locals.take("ref");
        let what = locals.take("what");
        if world
            .is_instance(
                &ref_,
                &world
                    .look_up("terminal_backends.hosted_scope:ProcessRef")
                    .await?,
            )
            .await?
        {
            if !equal(
                world,
                &world.get(&ref_, "sandbox").await?,
                &world.get(&this, "sandbox.key").await?,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "terminal_backends.hosted_scope:CrossAgentHandleRefused",
                        Args::new([{
                            let mut shown_1 = String::new();
                            shown_1 += &shown(world, &what, ' ', "").await?;
                            shown_1
                                .push_str(" names a process in another agent's sandbox; refused");
                            Val::from(shown_1)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            return world.get(&ref_, "name").await;
        }
        Ok(ref_.clone())
    })
}

/// `terminal_backends.hosted_scope:ScopedEnvironment.__repr__`
fn scoped_environment_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("ScopedEnvironment(");
            shown_1 += &shown(world, &world.get(&this, "_inner").await?, 'r', "").await?;
            shown_1.push_str(", ");
            shown_1 += &shown(world, &world.get(&this, "sandbox.key").await?, ' ', "").await?;
            shown_1.push_str(")");
            Val::from(shown_1)
        })
    })
}

/// `terminal_backends.hosted_scope:_scoped_call`
fn scoped_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fn_ = locals.shared("fn");
        let identity = locals.shared("identity");
        let what = locals.shared("what");
        let call_ = world
            .call(
                &call(world, "functools:wraps", Args::new([fn_.get()])).await?,
                "__call__",
                Args::new([world.closure(
                    "terminal_backends.hosted_scope:_scoped_call.<locals>.call",
                    &[],
                    scoped_call_call,
                    vec![
                        Param {
                            name: "args",
                            kind: "*",
                            default: None,
                        },
                        Param {
                            name: "kwargs",
                            kind: "**",
                            default: None,
                        },
                    ],
                    &[("fn", &fn_), ("identity", &identity), ("what", &what)],
                )]),
            )
            .await?;
        Ok(call_.clone())
    })
}

/// `terminal_backends.hosted_scope:_scoped_call.<locals>.call`
fn scoped_call_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        let fn_ = locals.shared("fn");
        let identity = locals.shared("identity");
        let what = locals.shared("what");
        call(
            world,
            "terminal_backends.hosted_scope:require_identity",
            Args::new([identity.get(), what.get()]),
        )
        .await?;
        world
            .call(
                &fn_.get(),
                "__call__",
                Args::default()
                    .all(&args_, world)
                    .await?
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await
    })
}

/// `terminal_backends.hosted_scope:ScopedPipe.__init__`
fn scoped_pipe_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let pipe = locals.take("pipe");
        let identity = locals.take("identity");
        call(
            world,
            "builtins:object.__setattr__",
            Args::new([this.clone(), text("_pipe"), pipe.clone()]),
        )
        .await?;
        call(
            world,
            "builtins:object.__setattr__",
            Args::new([this.clone(), text("_identity"), identity.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `terminal_backends.hosted_scope:ScopedPipe._op`
fn scoped_pipe_op(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let what = locals.take("what");
        call(
            world,
            "terminal_backends.hosted_scope:require_identity",
            Args::new([world.get(&this, "_identity").await?, {
                let mut shown_1 = String::new();
                shown_1.push_str("stream ");
                shown_1 += &shown(world, &what, ' ', "").await?;
                Val::from(shown_1)
            }]),
        )
        .await?;
        world.get(&this, "_pipe").await
    })
}

/// `terminal_backends.hosted_scope:ScopedPipe.read`
fn scoped_pipe_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let size = locals.take("size");
        world
            .call(
                &world.call(&this, "_op", Args::new([text("read")])).await?,
                "read",
                Args::new([size.clone()]),
            )
            .await
    })
}

/// `terminal_backends.hosted_scope:ScopedPipe.read1`
fn scoped_pipe_read1(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let size = locals.take("size");
        let pipe = world.call(&this, "_op", Args::new([text("read1")])).await?;
        Ok(
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([pipe.clone(), text("read1")]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(&pipe, "read1", Args::new([size.clone()]))
                    .await?
            } else {
                world.call(&pipe, "read", Args::new([size.clone()])).await?
            },
        )
    })
}

/// `terminal_backends.hosted_scope:ScopedPipe.readline`
fn scoped_pipe_readline(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let size = locals.take("size");
        world
            .call(
                &world
                    .call(&this, "_op", Args::new([text("readline")]))
                    .await?,
                "readline",
                Args::new([size.clone()]),
            )
            .await
    })
}

/// `terminal_backends.hosted_scope:ScopedPipe.readlines`
fn scoped_pipe_readlines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let hint = locals.take("hint");
        world
            .call(
                &world
                    .call(&this, "_op", Args::new([text("readlines")]))
                    .await?,
                "readlines",
                Args::new([hint.clone()]),
            )
            .await
    })
}

/// `terminal_backends.hosted_scope:ScopedPipe.readinto`
fn scoped_pipe_readinto(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let buffer = locals.take("buffer");
        world
            .call(
                &world
                    .call(&this, "_op", Args::new([text("readinto")]))
                    .await?,
                "readinto",
                Args::new([buffer.clone()]),
            )
            .await
    })
}

/// `terminal_backends.hosted_scope:ScopedPipe.write`
fn scoped_pipe_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        world
            .call(
                &world.call(&this, "_op", Args::new([text("write")])).await?,
                "write",
                Args::new([data.clone()]),
            )
            .await
    })
}

/// `terminal_backends.hosted_scope:ScopedPipe.writelines`
fn scoped_pipe_writelines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let lines = locals.take("lines");
        world
            .call(
                &world
                    .call(&this, "_op", Args::new([text("writelines")]))
                    .await?,
                "writelines",
                Args::new([lines.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `terminal_backends.hosted_scope:ScopedPipe.flush`
fn scoped_pipe_flush(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.call(&this, "_op", Args::new([text("flush")])).await?,
                "flush",
                Args::default(),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `terminal_backends.hosted_scope:ScopedPipe.close`
fn scoped_pipe_close(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.call(&this, "_op", Args::new([text("close")])).await?,
                "close",
                Args::default(),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `terminal_backends.hosted_scope:ScopedPipe.closed`
fn scoped_pipe_closed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:bool",
            Args::new([world
                .get(
                    &world
                        .call(&this, "_op", Args::new([text("closed")]))
                        .await?,
                    "closed",
                )
                .await?]),
        )
        .await
    })
}

/// `terminal_backends.hosted_scope:ScopedPipe.readable`
fn scoped_pipe_readable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &world
                        .call(&this, "_op", Args::new([text("readable")]))
                        .await?,
                    "readable",
                    Args::default(),
                )
                .await?]),
        )
        .await
    })
}

/// `terminal_backends.hosted_scope:ScopedPipe.writable`
fn scoped_pipe_writable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &world
                        .call(&this, "_op", Args::new([text("writable")]))
                        .await?,
                    "writable",
                    Args::default(),
                )
                .await?]),
        )
        .await
    })
}

/// `terminal_backends.hosted_scope:ScopedPipe.__setattr__`
fn scoped_pipe_setattr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        return Err(raised(
            world,
            &call(
                world,
                "builtins:AttributeError",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("a hosted process pipe has no settable attribute ");
                    shown_1 += &shown(world, &name, 'r', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?,
        )
        .await);
    })
}

/// `terminal_backends.hosted_scope:ScopedPipe.__iter__`
fn scoped_pipe_iter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&this, "_op", Args::new([text("iteration")]))
            .await?;
        Ok(this.clone())
    })
}

/// `terminal_backends.hosted_scope:ScopedPipe.__next__`
fn scoped_pipe_next(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let line = world
            .call(
                &world
                    .call(&this, "_op", Args::new([text("iteration")]))
                    .await?,
                "readline",
                Args::default(),
            )
            .await?;
        if !world.is_true(&line).await? {
            return Err(raised(world, &world.name("builtins:StopIteration")?).await);
        }
        Ok(line.clone())
    })
}

/// `terminal_backends.hosted_scope:ScopedPipe.__enter__`
fn scoped_pipe_enter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&this, "_op", Args::new([text("context")]))
            .await?;
        Ok(this.clone())
    })
}

/// `terminal_backends.hosted_scope:ScopedPipe.__exit__`
fn scoped_pipe_exit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.call(&this, "close", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `terminal_backends.hosted_scope:ScopedPipe.__repr__`
fn scoped_pipe_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("ScopedPipe(");
            shown_1 += &shown(world, &world.get(&this, "_identity.key").await?, ' ', "").await?;
            shown_1.push_str(")");
            Val::from(shown_1)
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "terminal_backends.hosted_scope:SandboxIdentity.key",
        sandbox_identity_key
    ),
    code!("terminal_backends.hosted_scope:hosted_scope", hosted_scope),
    code!(
        "terminal_backends.hosted_scope:sandbox_identity",
        sandbox_identity
    ),
    code!(
        "terminal_backends.hosted_scope:current_sandbox_key",
        current_sandbox_key
    ),
    code!(
        "terminal_backends.hosted_scope:sandbox_visible",
        sandbox_visible
    ),
    code!(
        "terminal_backends.hosted_scope:sandbox_lexical_path",
        sandbox_lexical_path
    ),
    code!(
        "terminal_backends.hosted_scope:producer_fields",
        producer_fields
    ),
    code!(
        "terminal_backends.hosted_scope:event_visible",
        event_visible
    ),
    code!(
        "terminal_backends.hosted_scope:require_identity",
        require_identity
    ),
    code!("terminal_backends.hosted_scope:admit_env", admit_env),
    code!(
        "terminal_backends.hosted_scope:create_hosted_environment",
        create_hosted_environment
    ),
    code!(
        "terminal_backends.hosted_scope:accepts_scope",
        accepts_scope
    ),
    code!(
        "terminal_backends.hosted_scope:require_hosted_interface",
        require_hosted_interface
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedEnvironment.__init__",
        scoped_environment_init
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedEnvironment.__getattr__",
        scoped_environment_getattr
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedEnvironment.__setattr__",
        scoped_environment_setattr
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedEnvironment._guarded",
        scoped_environment_guarded
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedEnvironment._guarded.<locals>.call",
        scoped_environment_guarded_call
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedEnvironment._lifecycle",
        scoped_environment_lifecycle
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedEnvironment._lifecycle.<locals>.call",
        scoped_environment_lifecycle_call
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedEnvironment.start_process",
        scoped_environment_start_process
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedEnvironment.attach_process",
        scoped_environment_attach_process
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedEnvironment.stop_process",
        scoped_environment_stop_process
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedEnvironment._guard_stream",
        scoped_environment_guard_stream
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedEnvironment._own_name",
        scoped_environment_own_name
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedEnvironment.__repr__",
        scoped_environment_repr
    ),
    code!("terminal_backends.hosted_scope:_scoped_call", scoped_call),
    code!(
        "terminal_backends.hosted_scope:_scoped_call.<locals>.call",
        scoped_call_call
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedPipe.__init__",
        scoped_pipe_init
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedPipe._op",
        scoped_pipe_op
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedPipe.read",
        scoped_pipe_read
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedPipe.read1",
        scoped_pipe_read1
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedPipe.readline",
        scoped_pipe_readline
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedPipe.readlines",
        scoped_pipe_readlines
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedPipe.readinto",
        scoped_pipe_readinto
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedPipe.write",
        scoped_pipe_write
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedPipe.writelines",
        scoped_pipe_writelines
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedPipe.flush",
        scoped_pipe_flush
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedPipe.close",
        scoped_pipe_close
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedPipe.closed",
        scoped_pipe_closed
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedPipe.readable",
        scoped_pipe_readable
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedPipe.writable",
        scoped_pipe_writable
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedPipe.__setattr__",
        scoped_pipe_setattr
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedPipe.__iter__",
        scoped_pipe_iter
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedPipe.__next__",
        scoped_pipe_next
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedPipe.__enter__",
        scoped_pipe_enter
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedPipe.__exit__",
        scoped_pipe_exit
    ),
    code!(
        "terminal_backends.hosted_scope:ScopedPipe.__repr__",
        scoped_pipe_repr
    ),
];
