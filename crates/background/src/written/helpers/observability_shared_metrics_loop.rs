//! `hermes_cli.observability.shared_metrics_loop` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.observability.shared_metrics_loop:_bound_home`
fn bound_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hermes_home = locals.take("hermes_home");
        if !world.is_true(&hermes_home).await? {
            locals.give(Val::None).await?;
            return Ok(Val::None);
        }
        let reset_hermes_home_override = world
            .look_up("hermes_constants:reset_hermes_home_override")
            .await?;
        let set_hermes_home_override = world
            .look_up("hermes_constants:set_hermes_home_override")
            .await?;
        let token = world
            .call(
                &set_hermes_home_override,
                "__call__",
                Args::new([hermes_home.clone()]),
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
                    &reset_hermes_home_override,
                    "__call__",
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

/// `hermes_cli.observability.shared_metrics_loop:_emit`
fn emit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mark_attr = locals.take("mark_attr");
        let build = locals.take("build");
        let hermes_home = locals.take("hermes_home");
        let raw = locals.take("raw");
        let mut done_1 = block(async {
            let contract = world
                .look_up("hermes_cli.observability.shared_metrics_contract")
                .await?;
            let emit_mark = world
                .look_up("hermes_cli.observability.shared_metrics_events:_emit")
                .await?;
            let scope_2 = call(
                world,
                "hermes_cli.observability.shared_metrics_loop:_bound_home",
                Args::new([hermes_home.clone()]),
            )
            .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                world
                    .call(
                        &emit_mark,
                        "__call__",
                        Args::new([
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([contract.clone(), mark_attr.clone()]),
                            )
                            .await?,
                            build.clone(),
                        ])
                        .all_named(&raw, world)
                        .await?,
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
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
                                .look_up("hermes_cli.observability.shared_metrics_loop:logger")
                                .await?,
                            "debug",
                            Args::new([text("Shared-metrics %s not recorded"), mark_attr.clone()])
                                .with("exc_info", error_4.clone()),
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

/// `hermes_cli.observability.shared_metrics_loop:_norm`
fn norm(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = value.clone();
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
            .await
    })
}

/// `hermes_cli.observability.shared_metrics_loop:_terminal_failure`
fn terminal_failure(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        if equal(
            world,
            &world
                .call(&data, "get", Args::new([text("exit_code")]))
                .await?,
            &Val::Int(124),
        )
        .await?
        {
            return Ok(text("timeout"));
        }
        Ok(
            if world
                .is_true(&world.call(&data, "get", Args::new([text("error")])).await?)
                .await?
            {
                text("tool_error")
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.observability.shared_metrics_loop:_code_failure`
fn code_failure(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        let status = call(
            world,
            "hermes_cli.observability.shared_metrics_loop:_norm",
            Args::new([world
                .call(&data, "get", Args::new([text("status")]))
                .await?]),
        )
        .await?;
        if contains(
            world,
            &world
                .look_up("hermes_cli.observability.shared_metrics_loop:_STATUS_ERROR_CLASSES")
                .await?,
            &status,
        )
        .await?
        {
            return item(
                world,
                &world
                    .look_up("hermes_cli.observability.shared_metrics_loop:_STATUS_ERROR_CLASSES")
                    .await?,
                &status,
            )
            .await;
        }
        if (equal(world, &status, &text("error")).await?)
            && world
                .is_true(&world.call(&data, "get", Args::new([text("error")])).await?)
                .await?
            && !(world
                .is_true(
                    &world
                        .call(&data, "get", Args::new([text("output")]))
                        .await?,
                )
                .await?)
        {
            return Ok(text("tool_error"));
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_loop:_browser_failure`
fn browser_failure(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        Ok(
            if matches!(
                world
                    .call(&data, "get", Args::new([text("success")]))
                    .await?,
                Val::Bool(false)
            ) || world
                .is_true(&world.call(&data, "get", Args::new([text("error")])).await?)
                .await?
            {
                text("tool_error")
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.observability.shared_metrics_loop:unmetered_backend_calls`
fn unmetered_backend_calls(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = world
            .call(
                &world
                    .look_up("hermes_cli.observability.shared_metrics_loop:_UNMETERED")
                    .await?,
                "set",
                Args::new([Val::Bool(true)]),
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
                        .look_up("hermes_cli.observability.shared_metrics_loop:_UNMETERED")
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

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.observability.shared_metrics_loop:_bound_home",
        bound_home
    ),
    code!("hermes_cli.observability.shared_metrics_loop:_emit", emit),
    code!("hermes_cli.observability.shared_metrics_loop:_norm", norm),
    code!(
        "hermes_cli.observability.shared_metrics_loop:_terminal_failure",
        terminal_failure
    ),
    code!(
        "hermes_cli.observability.shared_metrics_loop:_code_failure",
        code_failure
    ),
    code!(
        "hermes_cli.observability.shared_metrics_loop:_browser_failure",
        browser_failure
    ),
    code!(
        "hermes_cli.observability.shared_metrics_loop:unmetered_backend_calls",
        unmetered_backend_calls
    ),
];
