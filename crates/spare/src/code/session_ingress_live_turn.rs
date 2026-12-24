//! `gateway.session_ingress_live_turn` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_ingress_live_turn:answers_live_turn`
fn answers_live_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let runner = locals.take("runner");
        let event = locals.take("event");
        if world
            .is_true(&world.call(&event, "get_command", Args::default()).await?)
            .await?
            || world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([event.clone(), text("internal"), Val::Bool(false)]),
                    )
                    .await?,
                )
                .await?
            || world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            world.get(&event, "source").await?,
                            text("is_bot"),
                            Val::Bool(false),
                        ]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        let replay = call(
            world,
            "gateway.session_ingress_live_turn:_replay_key",
            Args::new([event.clone()]),
        )
        .await?;
        let consumed = world
            .wait(
                call(
                    world,
                    "gateway.session_ingress_live_turn:_route",
                    Args::new([runner.clone(), event.clone()]),
                )
                .await?,
            )
            .await?;
        if world.is_true(&consumed).await? && !replay.is_none() {
            call(
                world,
                "gateway.session_ingress_live_turn:_remember",
                Args::new([replay.clone()]),
            )
            .await?;
        }
        Ok(consumed.clone())
    })
}

/// `gateway.session_ingress_live_turn:_remember`
fn remember(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let replay = locals.take("replay");
        let new_1 = Val::None;
        put_item(
            world,
            &world
                .look_up("gateway.session_ingress_live_turn:_consumed")
                .await?,
            &replay,
            new_1,
        )
        .await?;
        while ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world
                    .look_up("gateway.session_ingress_live_turn:_consumed")
                    .await?]),
            )
            .await?,
            &world
                .look_up("gateway.session_ingress_live_turn:_CONSUMED_MAX")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            world
                .call(
                    &world
                        .look_up("gateway.session_ingress_live_turn:_consumed")
                        .await?,
                    "popitem",
                    Args::default().with("last", Val::Bool(false)),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `gateway.session_ingress_live_turn:remember_stopped`
fn remember_stopped(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let mut replay = Val::None;
        if !{
            replay = call(
                world,
                "gateway.session_ingress_live_turn:_replay_key",
                Args::new([event.clone()]),
            )
            .await?;
            replay.clone()
        }
        .is_none()
        {
            call(
                world,
                "gateway.session_ingress_live_turn:_remember",
                Args::new([call(
                    world,
                    "gateway.session_ingress_live_turn:_stopped_key",
                    Args::new([event.clone(), replay.clone()]),
                )
                .await?]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `gateway.session_ingress_live_turn:_route`
fn route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let runner = locals.take("runner");
        let event = locals.take("event");
        let source = world.get(&event, "source").await?;
        let key = world
            .call(
                &runner,
                "_session_key_for_source",
                Args::new([source.clone()]),
            )
            .await?;
        let reply = world
            .wait(
                world
                    .call(
                        &runner,
                        "_hm_pending_reply_intercepts",
                        Args::new([event.clone(), source.clone(), key.clone()]),
                    )
                    .await?,
            )
            .await?;
        if !reply.is_none() {
            world
                .set(&event, "_consumer_reply", {
                    let first_1 = reply.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        Val::None
                    }
                })
                .await?;
            return Ok(Val::Bool(true));
        }
        let running = world
            .call(&runner, "_is_session_running", Args::new([key.clone()]))
            .await?;
        if world.is_true(&running).await?
            && world
                .is_true(
                    &world
                        .wait(
                            world
                                .call(
                                    &runner,
                                    "_route_plaintext_approval_while_busy",
                                    Args::new([event.clone(), key.clone()]),
                                )
                                .await?,
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::Bool(true));
        }
        if world
            .is_true(
                &world
                    .call(&runner, "_mute_drops", Args::new([event.clone()]))
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        Ok({
            let first_2 = running.clone();
            if world.is_true(&first_2).await? {
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .wait(
                            world
                                .call(
                                    &runner,
                                    "_hm_busy_preempt",
                                    Args::new([event.clone(), source.clone(), key.clone()]),
                                )
                                .await?,
                        )
                        .await?]),
                )
                .await?
            } else {
                first_2
            }
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "gateway.session_ingress_live_turn:answers_live_turn",
        answers_live_turn
    ),
    code!("gateway.session_ingress_live_turn:_remember", remember),
    code!(
        "gateway.session_ingress_live_turn:remember_stopped",
        remember_stopped
    ),
    code!("gateway.session_ingress_live_turn:_route", route),
];
