//! `hermes_cli.lifecycle` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.lifecycle:_observe`
fn observe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hook_name = locals.take("hook_name");
        let kwargs = locals.take("kwargs");
        let safe_worker_enabled = world
            .look_up("agent.safe_worker_policy:safe_worker_enabled")
            .await?;
        if world
            .is_true(
                &world
                    .call(&safe_worker_enabled, "__call__", Args::default())
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let observe_lifecycle = world
                .look_up("hermes_cli.observability:observe_lifecycle")
                .await?;
            world
                .call(
                    &observe_lifecycle,
                    "__call__",
                    Args::new([hook_name.clone()])
                        .all_named(&kwargs, world)
                        .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.lifecycle:logger").await?,
                            "warning",
                            Args::new([text("Built-in observability hook failed")])
                                .with("exc_info", error_2.clone()),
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
        Ok(Val::None)
    })
}

/// `hermes_cli.lifecycle:_plugin_hooks`
fn plugin_hooks(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hook_name = locals.take("hook_name");
        let kwargs = locals.take("kwargs");
        let plugins = world.look_up("hermes_cli.plugins").await?;
        world
            .call(
                &plugins,
                "invoke_hook",
                Args::new([hook_name.clone()])
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await
    })
}

/// `hermes_cli.lifecycle:invoke_hook`
fn invoke_hook(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hook_name = locals.take("hook_name");
        let kwargs = locals.take("kwargs");
        let safe_worker_enabled = world
            .look_up("agent.safe_worker_policy:safe_worker_enabled")
            .await?;
        if world
            .is_true(
                &world
                    .call(&safe_worker_enabled, "__call__", Args::default())
                    .await?,
            )
            .await?
        {
            return Ok(list(vec![]));
        }
        call(
            world,
            "hermes_cli.lifecycle:_observe",
            Args::new([hook_name.clone()])
                .all_named(&kwargs, world)
                .await?,
        )
        .await?;
        call(
            world,
            "hermes_cli.lifecycle:_plugin_hooks",
            Args::new([hook_name.clone()])
                .all_named(&kwargs, world)
                .await?,
        )
        .await
    })
}

/// `hermes_cli.lifecycle:ainvoke_hook`
fn ainvoke_hook(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hook_name = locals.take("hook_name");
        let kwargs = locals.take("kwargs");
        call(
            world,
            "hermes_cli.lifecycle:_observe",
            Args::new([hook_name.clone()])
                .all_named(&kwargs, world)
                .await?,
        )
        .await?;
        let plugins = world.look_up("hermes_cli.plugins").await?;
        world
            .wait(
                world
                    .call(
                        &plugins,
                        "ainvoke_hook",
                        Args::new([hook_name.clone()])
                            .all_named(&kwargs, world)
                            .await?,
                    )
                    .await?,
            )
            .await
    })
}

/// `hermes_cli.lifecycle:has_hook`
fn has_hook(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hook_name = locals.take("hook_name");
        let safe_worker_enabled = world
            .look_up("agent.safe_worker_policy:safe_worker_enabled")
            .await?;
        if world
            .is_true(
                &world
                    .call(&safe_worker_enabled, "__call__", Args::default())
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
            let handles_hook = world
                .look_up("hermes_cli.observability:handles_hook")
                .await?;
            if world
                .is_true(
                    &world
                        .call(&handles_hook, "__call__", Args::new([hook_name.clone()]))
                        .await?,
                )
                .await?
            {
                return Ok(Flow::Return(Val::Bool(true)));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.lifecycle:logger").await?,
                            "warning",
                            Args::new([text("Unable to inspect built-in observability hooks")])
                                .with("exc_info", error_2.clone()),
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
        let plugins = world.look_up("hermes_cli.plugins").await?;
        world
            .call(&plugins, "has_hook", Args::new([hook_name.clone()]))
            .await
    })
}

/// `hermes_cli.lifecycle:hook_known_unused`
fn hook_known_unused(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hook_name = locals.take("hook_name");
        let safe_worker_enabled = world
            .look_up("agent.safe_worker_policy:safe_worker_enabled")
            .await?;
        if world
            .is_true(
                &world
                    .call(&safe_worker_enabled, "__call__", Args::default())
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        let handled_hooks = world
            .look_up("hermes_cli.observability.relay_shared_metrics:HANDLED_HOOKS")
            .await?;
        if contains(world, &handled_hooks, &hook_name).await? {
            return Ok(Val::Bool(false));
        }
        let plugins = world.look_up("hermes_cli.plugins").await?;
        world
            .call(
                &plugins,
                "hook_unused_nowait",
                Args::new([hook_name.clone()]),
            )
            .await
    })
}

/// `hermes_cli.lifecycle:session_end_messages`
fn session_end_messages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let results = locals.take("results");
        let messages = list(vec![]);
        let mut each_1 = Each::of(world, &{
            let first_3 = results.clone();
            if world.is_true(&first_3).await? {
                first_3
            } else {
                Val::tuple([])
            }
        })
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let result = thing_2;
            let text_ = if world
                .is_instance(&result, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(&result, "get", Args::new([text("message")]))
                    .await?
            } else {
                result.clone()
            };
            if world
                .is_instance(&text_, &world.name("builtins:str")?)
                .await?
                && world
                    .is_true(&world.call(&text_, "strip", Args::default()).await?)
                    .await?
            {
                world
                    .call(
                        &messages,
                        "append",
                        Args::new([world.call(&text_, "strip", Args::default()).await?]),
                    )
                    .await?;
            }
        }
        Ok(messages.clone())
    })
}

/// `hermes_cli.lifecycle:finalize_session`
fn finalize_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kwargs = locals.take("kwargs");
        call(
            world,
            "hermes_cli.lifecycle:_observe",
            Args::new([text("on_session_finalize")])
                .all_named(&kwargs, world)
                .await?,
        )
        .await?;
        let session_id = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = world
                    .call(&kwargs, "get", Args::new([text("session_id")]))
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        if world.is_true(&session_id).await? {
            let mut done_2 = block(async {
                let relay_runtime = world.look_up("agent.relay_runtime").await?;
                world
                    .call(
                        &world.get(&relay_runtime, "SESSION_COORDINATOR").await?,
                        "finalize_conversation",
                        Args::default()
                            .with(
                                "profile_key",
                                world
                                    .call(&relay_runtime, "current_profile_key", Args::default())
                                    .await?,
                            )
                            .with("session_id", session_id.clone()),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_3) = &done_2 {
                let error_3 = error_3.clone();
                if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                    done_2 = block(async {
                        world
                            .call(
                                &world.look_up("hermes_cli.lifecycle:logger").await?,
                                "warning",
                                Args::new([text("Core Relay session finalization failed")])
                                    .with("exc_info", error_3.clone()),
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
        }
        call(
            world,
            "hermes_cli.lifecycle:_plugin_hooks",
            Args::new([text("on_session_finalize")])
                .all_named(&kwargs, world)
                .await?,
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.lifecycle:_observe", observe),
    code!("hermes_cli.lifecycle:_plugin_hooks", plugin_hooks),
    code!("hermes_cli.lifecycle:invoke_hook", invoke_hook),
    code!("hermes_cli.lifecycle:ainvoke_hook", ainvoke_hook),
    code!("hermes_cli.lifecycle:has_hook", has_hook),
    code!("hermes_cli.lifecycle:hook_known_unused", hook_known_unused),
    code!(
        "hermes_cli.lifecycle:session_end_messages",
        session_end_messages
    ),
    code!("hermes_cli.lifecycle:finalize_session", finalize_session),
];
