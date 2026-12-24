//! `gateway.session_moa_turn` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_moa_turn:default_preset`
fn default_preset(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let load_config = world.look_up("hermes_cli.config:load_config").await?;
        let normalize_moa_config = world
            .look_up("hermes_cli.moa_config:normalize_moa_config")
            .await?;
        let mut done_1 = block(async {
            let cfg = world
                .wait(call(world, "asyncio:to_thread", Args::new([load_config.clone()])).await?)
                .await?;
            return Ok(Flow::Return(
                item(
                    world,
                    &world
                        .call(
                            &normalize_moa_config,
                            "__call__",
                            Args::new([
                                if world
                                    .is_instance(&cfg, &world.name("builtins:dict")?)
                                    .await?
                                {
                                    world.call(&cfg, "get", Args::new([text("moa")])).await?
                                } else {
                                    NewDict::default().done()
                                },
                            ]),
                        )
                        .await?,
                    &text("default_preset"),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("gateway.session_moa_turn:logger").await?,
                            "warning",
                            Args::new([text(
                                "/moa: config unreadable, using the default MoA preset",
                            )])
                            .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(
                        item(
                            world,
                            &world
                                .call(
                                    &normalize_moa_config,
                                    "__call__",
                                    Args::new([NewDict::default().done()]),
                                )
                                .await?,
                            &text("default_preset"),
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

/// `gateway.session_moa_turn:admit_moa_turn`
fn admit_moa_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let runner = locals.take("runner");
        let event = locals.take("event");
        let source = locals.take("source");
        let session_key = locals.take("session_key");
        let preset = locals.take("preset");
        if (equal(
            world,
            &world.get(&source, "platform").await?,
            &world
                .get(
                    &world.look_up("gateway.session_moa_turn:Platform").await?,
                    "LOCAL",
                )
                .await?,
        )
        .await?)
            || !(world
                .is_true(
                    &world
                        .call(
                            &runner,
                            "_command_turn_admitted",
                            Args::new([event.clone(), session_key.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        world.set(&event, "_moa_preset", preset.clone()).await?;
        Ok(Val::Bool(true))
    })
}

/// `gateway.session_moa_turn:stamp_moa_turn`
fn stamp_moa_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let envelope = locals.take("envelope");
        let mut preset = Val::None;
        if world
            .is_true(&{
                preset = call(
                    world,
                    "builtins:getattr",
                    Args::new([event.clone(), text("_moa_preset"), Val::None]),
                )
                .await?;
                preset.clone()
            })
            .await?
        {
            put_item(world, &envelope, &text("moa_turn_v1"), {
                let new_1 = NewDict::default();
                new_1.put(text("preset"), preset.clone());
                new_1.done()
            })
            .await?;
        }
        Ok(Val::None)
    })
}

/// `gateway.session_moa_turn:restore_moa_turn`
fn restore_moa_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let envelope = locals.take("envelope");
        let event = locals.take("event");
        if contains(world, &envelope, &text("moa_turn_v1")).await? {
            world
                .set(
                    &event,
                    "_moa_preset",
                    item(
                        world,
                        &item(world, &envelope, &text("moa_turn_v1")).await?,
                        &text("preset"),
                    )
                    .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `gateway.session_moa_turn:arm_admitted_moa`
fn arm_admitted_moa(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let runner = locals.take("runner");
        let session_key = locals.take("session_key");
        let event = locals.take("event");
        let preset = call(
            world,
            "builtins:getattr",
            Args::new([event.clone(), text("_moa_preset"), Val::None]),
        )
        .await?;
        if !world.is_true(&preset).await? {
            return Ok(Val::None);
        }
        world
            .call(
                &runner,
                "_claim_one_turn_restore",
                Args::new([session_key.clone()]),
            )
            .await?;
        let new_1 = call(
            world,
            "gateway.session_moa_turn:moa_override",
            Args::new([preset.clone()]),
        )
        .await?;
        world
            .set(
                &world
                    .get(
                        &world
                            .call(&runner, "_session_state", Args::new([session_key.clone()]))
                            .await?,
                        "conversation",
                    )
                    .await?,
                "model_override",
                new_1,
            )
            .await?;
        world
            .call(
                &runner,
                "_evict_cached_agent",
                Args::new([session_key.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_moa_turn:queue_busy_moa`
fn queue_busy_moa(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let runner = locals.take("runner");
        let event = locals.take("event");
        let session_key = locals.take("session_key");
        let source = locals.take("source");
        let t = world.look_up("agent.i18n:t").await?;
        let busy_accepted = world.look_up("gateway.run_busy:_busy_accepted").await?;
        let moa_usage = world.look_up("hermes_cli.moa_config:moa_usage").await?;
        let prompt = world
            .call(
                &world
                    .call(&event, "get_command_args", Args::default())
                    .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&prompt).await? {
            return world.call(&moa_usage, "__call__", Args::default()).await;
        }
        let adapter = world
            .call(
                &runner,
                "_delivery_adapter_for",
                Args::new([source.clone()]),
            )
            .await?;
        let queued = world
            .call(
                &runner,
                "_queued_turn_event",
                Args::new([event.clone(), prompt.clone(), Val::Bool(false)]),
            )
            .await?;
        let epoch = world
            .call(
                &runner,
                "_route_stop_epoch",
                Args::new([session_key.clone()]),
            )
            .await?;
        if adapter.is_none()
            || !(world
                .is_true(
                    &call(
                        world,
                        "gateway.session_moa_turn:admit_moa_turn",
                        Args::new([
                            runner.clone(),
                            queued.clone(),
                            source.clone(),
                            session_key.clone(),
                            world
                                .wait(
                                    call(
                                        world,
                                        "gateway.session_moa_turn:default_preset",
                                        Args::default(),
                                    )
                                    .await?,
                                )
                                .await?,
                        ]),
                    )
                    .await?,
                )
                .await?)
        {
            return world
                .call(&t, "__call__", Args::new([text("gateway.busy.reject_moa")]))
                .await;
        }
        world
            .wait(
                world
                    .call(&busy_accepted, "__call__", Args::default())
                    .await?,
            )
            .await?;
        world
            .wait(
                world
                    .call(
                        &runner,
                        "_queue_command_turn",
                        Args::new([
                            session_key.clone(),
                            event.clone(),
                            queued.clone(),
                            adapter.clone(),
                            world
                                .call(&t, "__call__", Args::new([text("gateway.queue.queued")]))
                                .await?,
                        ])
                        .with("stop_epoch", epoch.clone()),
                    )
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("gateway.session_moa_turn:default_preset", default_preset),
    code!("gateway.session_moa_turn:admit_moa_turn", admit_moa_turn),
    code!("gateway.session_moa_turn:stamp_moa_turn", stamp_moa_turn),
    code!(
        "gateway.session_moa_turn:restore_moa_turn",
        restore_moa_turn
    ),
    code!(
        "gateway.session_moa_turn:arm_admitted_moa",
        arm_admitted_moa
    ),
    code!("gateway.session_moa_turn:queue_busy_moa", queue_busy_moa),
];
