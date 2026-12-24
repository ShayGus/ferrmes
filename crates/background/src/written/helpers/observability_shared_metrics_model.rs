//! `hermes_cli.observability.shared_metrics_model` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.observability.shared_metrics_model:model_route`
fn model_route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let model = locals.take("model");
        world
            .call(
                &world
                    .look_up("hermes_cli.observability.shared_metrics_model:contract")
                    .await?,
                "model_call_fields",
                Args::new([{
                    let new_1 = NewDict::default();
                    new_1.put(text("provider"), provider.clone());
                    new_1.put(text("model"), model.clone());
                    new_1.done()
                }]),
            )
            .await
    })
}

/// `hermes_cli.observability.shared_metrics_model:record_model_friction`
fn record_model_friction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let signal = locals.take("signal");
        let mut session_id = locals.take("session_id");
        let agent = locals.take("agent");
        let mut provider = locals.take("provider");
        let mut model = locals.take("model");
        let hermes_home = locals.take("hermes_home");
        let turns = locals.take("turns");
        let mut token = Val::None;
        let mut done_1 = block(async {
            if world.is_true(&hermes_home).await? {
                let set_hermes_home_override = world
                    .look_up("hermes_constants:set_hermes_home_override")
                    .await?;
                token = world
                    .call(
                        &set_hermes_home_override,
                        "__call__",
                        Args::new([
                            call(world, "builtins:str", Args::new([hermes_home.clone()])).await?,
                        ]),
                    )
                    .await?;
            }
            let enabled = world
                .look_up("hermes_cli.observability.relay_shared_metrics:enabled")
                .await?;
            let record_session_friction = world
                .look_up("hermes_cli.observability.relay_shared_metrics:record_session_friction")
                .await?;
            if (!contains(
                world,
                &world
                    .get(
                        &world
                            .look_up("hermes_cli.observability.shared_metrics_model:contract")
                            .await?,
                        "FRICTION_SIGNALS",
                    )
                    .await?,
                &signal,
            )
            .await?)
                || !(world
                    .is_true(&world.call(&enabled, "__call__", Args::default()).await?)
                    .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            if !agent.is_none() {
                let [part_2, part_3] = unpack(
                    world,
                    &Val::tuple([
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([agent.clone(), text("provider"), provider.clone()]),
                        )
                        .await?,
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([agent.clone(), text("model"), model.clone()]),
                        )
                        .await?,
                    ]),
                )
                .await?;
                provider = part_2;
                model = part_3;
                session_id = {
                    let first_4 = call(
                        world,
                        "builtins:getattr",
                        Args::new([agent.clone(), text("session_id"), Val::None]),
                    )
                    .await?;
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        session_id.clone()
                    }
                };
            }
            world
                .call(
                    &record_session_friction,
                    "__call__",
                    Args::new([
                        signal.clone(),
                        call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_5 = session_id.clone();
                                if world.is_true(&first_5).await? {
                                    first_5
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        call(
                            world,
                            "hermes_cli.observability.shared_metrics_model:model_route",
                            Args::new([provider.clone(), model.clone()]),
                        )
                        .await?,
                        turns.clone(),
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.shared_metrics_model:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("Shared-metrics %s friction not recorded"),
                                signal.clone(),
                            ])
                            .with("exc_info", error_6.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        let end_7 = block(async {
            if !token.is_none() {
                let reset_hermes_home_override = world
                    .look_up("hermes_constants:reset_hermes_home_override")
                    .await?;
                world
                    .call(
                        &reset_hermes_home_override,
                        "__call__",
                        Args::new([token.clone()]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_7 {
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
        "hermes_cli.observability.shared_metrics_model:model_route",
        model_route
    ),
    code!(
        "hermes_cli.observability.shared_metrics_model:record_model_friction",
        record_model_friction
    ),
];
