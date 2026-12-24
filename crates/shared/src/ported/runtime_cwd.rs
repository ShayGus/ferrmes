//! `agent.runtime_cwd` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.runtime_cwd:_is_install_tree`
fn is_install_tree(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut p = locals.take("p");
        let mut done_1 = block(async {
            p = world.call(&p, "resolve", Args::default()).await?;
            Ok(Flow::Next)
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
        Ok(Val::Bool(
            (equal(
                world,
                &p,
                &world.look_up("agent.runtime_cwd:_PACKAGE_ROOT").await?,
            )
            .await?)
                || (contains(
                    world,
                    &world.get(&p, "parents").await?,
                    &world.look_up("agent.runtime_cwd:_PACKAGE_ROOT").await?,
                )
                .await?),
        ))
    })
}

/// `agent.runtime_cwd:set_session_cwd`
fn set_session_cwd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cwd = locals.take("cwd");
        world
            .call(
                &world.look_up("agent.runtime_cwd:_SESSION_CWD").await?,
                "set",
                Args::new([world
                    .call(
                        &{
                            let first_1 = cwd.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?]),
            )
            .await
    })
}

/// `agent.runtime_cwd:clear_session_cwd`
fn clear_session_cwd(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &world.look_up("agent.runtime_cwd:_SESSION_CWD").await?,
                "set",
                Args::new([text("")]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `agent.runtime_cwd:scoped_session_cwd`
fn scoped_session_cwd(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = world
            .call(
                &world.look_up("agent.runtime_cwd:_SESSION_CWD").await?,
                "get",
                Args::default(),
            )
            .await?;
        Ok(
            if is_same(&value, &world.look_up("agent.runtime_cwd:_UNSET").await?) {
                text("")
            } else {
                world
                    .call(
                        &call(world, "builtins:str", Args::new([value.clone()])).await?,
                        "strip",
                        Args::default(),
                    )
                    .await?
            },
        )
    })
}

/// `agent.runtime_cwd:reset_session_cwd`
fn reset_session_cwd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.take("token");
        world
            .call(
                &world.look_up("agent.runtime_cwd:_SESSION_CWD").await?,
                "reset",
                Args::new([token.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `agent.runtime_cwd:scope_terminal_cwd`
fn scope_terminal_cwd(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut terminal_env = Val::None;
        let mut done_1 = block(async {
            terminal_env = world
                .look_up("terminal_backends.terminal_scope:terminal_env")
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ImportError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "os:environ.get",
                            Args::new([text("TERMINAL_CWD"), text("")]),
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
        world
            .call(
                &terminal_env,
                "__call__",
                Args::new([text("TERMINAL_CWD"), text("")]),
            )
            .await
    })
}

/// `agent.runtime_cwd:_existing_dir`
fn existing_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let label = locals.take("label");
        let p = world
            .call(
                &call(world, "agent.runtime_cwd:Path", Args::new([raw.clone()])).await?,
                "expanduser",
                Args::default(),
            )
            .await?;
        if world
            .is_true(&world.call(&p, "is_dir", Args::default()).await?)
            .await?
        {
            return Ok(p.clone());
        }
        world
            .call(
                &world.look_up("agent.runtime_cwd:logger").await?,
                "warning",
                Args::new([text("%s does not exist: %s"), label.clone(), raw.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `agent.runtime_cwd:_resolve_configured_cwd`
fn resolve_configured_cwd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let override_is_final = locals.take("override_is_final");
        let include_session_override = locals.take("include_session_override");
        if world.is_true(&include_session_override).await? {
            let mut override_ = world
                .call(
                    &world.look_up("agent.runtime_cwd:_SESSION_CWD").await?,
                    "get",
                    Args::default(),
                )
                .await?;
            override_ = if is_same(
                &override_,
                &world.look_up("agent.runtime_cwd:_UNSET").await?,
            ) {
                text("")
            } else {
                world
                    .call(
                        &call(world, "builtins:str", Args::new([override_.clone()])).await?,
                        "strip",
                        Args::default(),
                    )
                    .await?
            };
            if world.is_true(&override_).await? {
                let p = call(
                    world,
                    "agent.runtime_cwd:_existing_dir",
                    Args::new([override_.clone(), text("configured working directory")]),
                )
                .await?;
                if !p.is_none() || world.is_true(&override_is_final).await? {
                    return Ok(p.clone());
                }
            }
        }
        let raw = world
            .call(
                &call(
                    world,
                    "agent.runtime_cwd:scope_terminal_cwd",
                    Args::default(),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        Ok(if world.is_true(&raw).await? {
            call(
                world,
                "agent.runtime_cwd:_existing_dir",
                Args::new([raw.clone(), text("TERMINAL_CWD")]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `agent.runtime_cwd:process_cwd`
fn process_cwd(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(world, "os:getcwd", Args::default()).await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:FileNotFoundError")?,
                    world.name("builtins:PermissionError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(text("")));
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

/// `agent.runtime_cwd:resolve_agent_cwd`
fn resolve_agent_cwd(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let first_1 = call(
                world,
                "agent.runtime_cwd:_resolve_configured_cwd",
                Args::default().with("override_is_final", Val::Bool(false)),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "agent.runtime_cwd:Path",
                    Args::new([call(world, "os:getcwd", Args::default()).await?]),
                )
                .await?
            }
        })
    })
}

/// `agent.runtime_cwd:resolve_context_cwd`
fn resolve_context_cwd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let include_session_override = locals.take("include_session_override");
        call(
            world,
            "agent.runtime_cwd:_resolve_configured_cwd",
            Args::default()
                .with("override_is_final", Val::Bool(true))
                .with("include_session_override", include_session_override.clone()),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("agent.runtime_cwd:_is_install_tree", is_install_tree),
    code!("agent.runtime_cwd:set_session_cwd", set_session_cwd),
    code!("agent.runtime_cwd:clear_session_cwd", clear_session_cwd),
    code!("agent.runtime_cwd:scoped_session_cwd", scoped_session_cwd),
    code!("agent.runtime_cwd:reset_session_cwd", reset_session_cwd),
    code!("agent.runtime_cwd:scope_terminal_cwd", scope_terminal_cwd),
    code!("agent.runtime_cwd:_existing_dir", existing_dir),
    code!(
        "agent.runtime_cwd:_resolve_configured_cwd",
        resolve_configured_cwd
    ),
    code!("agent.runtime_cwd:process_cwd", process_cwd),
    code!("agent.runtime_cwd:resolve_agent_cwd", resolve_agent_cwd),
    code!("agent.runtime_cwd:resolve_context_cwd", resolve_context_cwd),
];
