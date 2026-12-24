//! `hermes_cli.observability.shared_metrics_send_config` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.observability.shared_metrics_send_config:_endpoint_is_safe`
fn endpoint_is_safe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let endpoint = locals.take("endpoint");
        let mut parsed = Val::None;
        let mut done_1 = block(async {
            parsed = call(
                world,
                "hermes_cli.observability.shared_metrics_send_config:urlparse",
                Args::new([endpoint.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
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
        if equal(world, &world.get(&parsed, "scheme").await?, &text("https")).await? {
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool(
            (equal(world, &world.get(&parsed, "scheme").await?, &text("http")).await?)
                && (contains(
                    world,
                    &world
                        .look_up("hermes_cli.observability.shared_metrics_send_config:_LOCAL_HOSTS")
                        .await?,
                    &{
                        let first_3 = world.get(&parsed, "hostname").await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            text("")
                        }
                    },
                )
                .await?),
        ))
    })
}

/// `hermes_cli.observability.shared_metrics_send_config:resolve_send_config`
fn resolve_send_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let raw = if world
            .is_instance(&config, &world.name("builtins:dict")?)
            .await?
        {
            config.clone()
        } else {
            NewDict::default().done()
        };
        let mut telemetry = world
            .call(&raw, "get", Args::new([text("telemetry")]))
            .await?;
        telemetry = if world
            .is_instance(&telemetry, &world.name("builtins:dict")?)
            .await?
        {
            telemetry.clone()
        } else {
            NewDict::default().done()
        };
        let mut shared = world
            .call(&telemetry, "get", Args::new([text("shared_metrics")]))
            .await?;
        shared = if world
            .is_instance(&shared, &world.name("builtins:dict")?)
            .await?
        {
            shared.clone()
        } else {
            NewDict::default().done()
        };
        let enabled = Val::Bool(matches!(
            world
                .call(&shared, "get", Args::new([text("enabled")]))
                .await?,
            Val::Bool(true)
        ));
        let send_requested = Val::Bool(matches!(
            world
                .call(&shared, "get", Args::new([text("send")]))
                .await?,
            Val::Bool(true)
        ));
        if world.is_true(&send_requested).await? && !world.is_true(&enabled).await? {
            if !(world.is_true(&world.look_up("hermes_cli.observability.shared_metrics_send_config:_warned_send_without_collection").await?).await?) {
put_global(world, "hermes_cli.observability.shared_metrics_send_config", "_warned_send_without_collection", Val::Bool(true)).await?;
world.call(&world.look_up("hermes_cli.observability.shared_metrics_send_config:logger").await?, "error", Args::new([text("telemetry.shared_metrics.send is true but telemetry.shared_metrics.enabled is false — nothing is collected, so nothing can be sent. Enable collection or turn sending off.")])).await?;
}
            return call(world, "hermes_cli.observability.shared_metrics_send_config:SendConfig", Args::default().with("enabled", Val::Bool(false)).with("send", Val::Bool(false)).with("endpoint", world.look_up("hermes_cli.observability.shared_metrics_send_config:DEFAULT_ENDPOINT").await?)).await;
        }
        let mut endpoint = world
            .call(&shared, "get", Args::new([text("endpoint")]))
            .await?;
        if !(world
            .is_instance(&endpoint, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_true(&world.call(&endpoint, "strip", Args::default()).await?)
                .await?)
        {
            endpoint = world
                .look_up("hermes_cli.observability.shared_metrics_send_config:DEFAULT_ENDPOINT")
                .await?;
        }
        endpoint = world.call(&endpoint, "strip", Args::default()).await?;
        if world.is_true(&send_requested).await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.observability.shared_metrics_send_config:_endpoint_is_safe",
                        Args::new([endpoint.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            world.call(&world.look_up("hermes_cli.observability.shared_metrics_send_config:logger").await?, "error", Args::new([text("Refusing to send shared metrics to %r: telemetry must use https (or a localhost http endpoint for testing)."), endpoint.clone()])).await?;
            return call(
                world,
                "hermes_cli.observability.shared_metrics_send_config:SendConfig",
                Args::default()
                    .with("enabled", enabled.clone())
                    .with("send", Val::Bool(false))
                    .with("endpoint", endpoint.clone()),
            )
            .await;
        }
        call(
            world,
            "hermes_cli.observability.shared_metrics_send_config:SendConfig",
            Args::default()
                .with("enabled", enabled.clone())
                .with("send", send_requested.clone())
                .with("endpoint", endpoint.clone()),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.observability.shared_metrics_send_config:_endpoint_is_safe",
        endpoint_is_safe
    ),
    code!(
        "hermes_cli.observability.shared_metrics_send_config:resolve_send_config",
        resolve_send_config
    ),
];
