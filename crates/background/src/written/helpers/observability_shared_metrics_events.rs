//! `hermes_cli.observability.shared_metrics_events` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.observability.shared_metrics_events:_emit`
fn emit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mark = locals.take("mark");
        let build = locals.take("build");
        let raw = locals.take("raw");
        let mut done_1 = block(async {
            let enabled = world
                .look_up("hermes_cli.observability.relay_shared_metrics:enabled")
                .await?;
            let record_process_mark = world
                .look_up("hermes_cli.observability.relay_shared_metrics:record_process_mark")
                .await?;
            if !(world
                .is_true(&world.call(&enabled, "__call__", Args::default()).await?)
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            let data = world
                .call(
                    &build,
                    "__call__",
                    Args::default().all_named(&raw, world).await?,
                )
                .await?;
            if !data.is_none() {
                world
                    .call(
                        &record_process_mark,
                        "__call__",
                        Args::new([mark.clone(), data.clone()]),
                    )
                    .await?;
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
                            &world
                                .look_up("hermes_cli.observability.shared_metrics_events:logger")
                                .await?,
                            "debug",
                            Args::new([text("Shared-metrics %s not recorded"), mark.clone()])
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

/// `hermes_cli.observability.shared_metrics_events:emit_saved`
fn emit_saved(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let marks = locals.take("marks");
        let mut done_1 = block(async {
            let record_process_marks_saved = world
                .look_up("hermes_cli.observability.relay_shared_metrics:record_process_marks_saved")
                .await?;
            return Ok(Flow::Return(if world.is_true(&marks).await? {
                world
                    .call(
                        &record_process_marks_saved,
                        "__call__",
                        Args::new([marks.clone()]),
                    )
                    .await?
            } else {
                Val::Int(0)
            }));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.shared_metrics_events:logger")
                                .await?,
                            "debug",
                            Args::new([text("Shared-metrics recovered rows not recorded")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Int(0)));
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

/// `hermes_cli.observability.shared_metrics_events:record_setup_completed`
fn record_setup_completed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let surface = locals.take("surface");
        let provider = locals.take("provider");
        call(
            world,
            "hermes_cli.observability.shared_metrics_events:_emit",
            Args::new([
                world
                    .get(
                        &world
                            .look_up("hermes_cli.observability.shared_metrics_events:contract")
                            .await?,
                        "SETUP_COMPLETED_MARK",
                    )
                    .await?,
                world
                    .get(
                        &world
                            .look_up("hermes_cli.observability.shared_metrics_events:fields_")
                            .await?,
                        "setup_completed_fields",
                    )
                    .await?,
            ])
            .with("surface", surface.clone())
            .with("provider", provider.clone()),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_events:record_slash_command`
fn record_slash_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let surface = locals.take("surface");
        call(
            world,
            "hermes_cli.observability.shared_metrics_events:_emit",
            Args::new([
                world
                    .get(
                        &world
                            .look_up("hermes_cli.observability.shared_metrics_events:contract")
                            .await?,
                        "SLASH_COMMAND_MARK",
                    )
                    .await?,
                world
                    .get(
                        &world
                            .look_up("hermes_cli.observability.shared_metrics_events:fields_")
                            .await?,
                        "slash_command_fields",
                    )
                    .await?,
            ])
            .with("command", command.clone())
            .with("surface", surface.clone()),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_events:record_gateway_slash_command`
fn record_gateway_slash_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let command = world.call(&event, "get_command", Args::default()).await?;
        if !world.is_true(&command).await?
            || world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            event.clone(),
                            text("_slash_command_counted"),
                            Val::Bool(false),
                        ]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        world
            .set(&event, "_slash_command_counted", Val::Bool(true))
            .await?;
        call(
            world,
            "hermes_cli.observability.shared_metrics_events:record_slash_command",
            Args::default()
                .with("command", command.clone())
                .with("surface", text("gateway")),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_events:record_model_switch`
fn record_model_switch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let from_provider = locals.take("from_provider");
        let to_provider = locals.take("to_provider");
        let surface = locals.take("surface");
        let from_model = locals.take("from_model");
        let session_id = locals.take("session_id");
        call(
            world,
            "hermes_cli.observability.shared_metrics_events:_emit",
            Args::new([
                world
                    .get(
                        &world
                            .look_up("hermes_cli.observability.shared_metrics_events:contract")
                            .await?,
                        "MODEL_SWITCH_MARK",
                    )
                    .await?,
                world
                    .get(
                        &world
                            .look_up("hermes_cli.observability.shared_metrics_events:fields_")
                            .await?,
                        "model_switch_fields",
                    )
                    .await?,
            ])
            .with("from_provider", from_provider.clone())
            .with("to_provider", to_provider.clone())
            .with("surface", surface.clone()),
        )
        .await?;
        if world.is_true(&from_model).await? {
            let record_model_friction = world
                .look_up("hermes_cli.observability.shared_metrics_model:record_model_friction")
                .await?;
            world
                .call(
                    &record_model_friction,
                    "__call__",
                    Args::new([text("switch_away")])
                        .with("provider", from_provider.clone())
                        .with("model", from_model.clone()),
                )
                .await?;
        }
        if world.is_true(&session_id).await? {
            let mut done_1 = block(async {
                let record_model_switch_after = world
                    .look_up(
                        "hermes_cli.observability.relay_shared_metrics:record_model_switch_after",
                    )
                    .await?;
                world
                    .call(
                        &record_model_switch_after,
                        "__call__",
                        Args::new([
                            call(world, "builtins:str", Args::new([session_id.clone()])).await?
                        ]),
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
                                &world
                                    .look_up(
                                        "hermes_cli.observability.shared_metrics_events:logger",
                                    )
                                    .await?,
                                "debug",
                                Args::new([text("Shared-metrics model_switch_after not recorded")])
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
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_events:record_extension_install`
fn record_extension_install(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kind = locals.take("kind");
        let source = locals.take("source");
        let name = locals.take("name");
        let outcome = locals.take("outcome");
        let failure_class = locals.take("failure_class");
        let registry = locals.take("registry");
        let error = locals.take("error");
        let origin = locals.take("origin");
        call(
            world,
            "hermes_cli.observability.shared_metrics_events:_emit",
            Args::new([
                world
                    .get(
                        &world
                            .look_up("hermes_cli.observability.shared_metrics_events:contract")
                            .await?,
                        "EXTENSION_INSTALL_MARK",
                    )
                    .await?,
                world
                    .get(
                        &world
                            .look_up("hermes_cli.observability.shared_metrics_events:fields_")
                            .await?,
                        "extension_install_fields",
                    )
                    .await?,
            ])
            .with("kind", kind.clone())
            .with("source", source.clone())
            .with("name", name.clone())
            .with("outcome", outcome.clone())
            .with("failure_class", failure_class.clone())
            .with("registry", registry.clone())
            .with("error", error.clone())
            .with("origin", origin.clone()),
        )
        .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.observability.shared_metrics_events:_emit", emit),
    code!(
        "hermes_cli.observability.shared_metrics_events:emit_saved",
        emit_saved
    ),
    code!(
        "hermes_cli.observability.shared_metrics_events:record_setup_completed",
        record_setup_completed
    ),
    code!(
        "hermes_cli.observability.shared_metrics_events:record_slash_command",
        record_slash_command
    ),
    code!(
        "hermes_cli.observability.shared_metrics_events:record_gateway_slash_command",
        record_gateway_slash_command
    ),
    code!(
        "hermes_cli.observability.shared_metrics_events:record_model_switch",
        record_model_switch
    ),
    code!(
        "hermes_cli.observability.shared_metrics_events:record_extension_install",
        record_extension_install
    ),
];
