//! `bots.live_delivery` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `bots.live_delivery:owner_holds_delivery`
fn owner_holds_delivery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_home = locals.take("profile_home");
        let record = locals.take("record");
        let owner = call(
            world,
            "bots.live_delivery:find_canonical_live_owner",
            Args::new([profile_home.clone()]),
        )
        .await?;
        Ok({
            let first_1 = Val::Bool(!owner.is_none());
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(&record, "get", Args::new([text("admission_id")]))
                        .await?]),
                )
                .await?
            }
        })
    })
}

/// `bots.live_delivery:cancel_queued_delivery`
fn cancel_queued_delivery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_home = locals.take("profile_home");
        let delivery_id = locals.take("delivery_id");
        let error = locals.take("error");
        let reason = locals.take("reason");
        let key = call(
            world,
            "bots.live_delivery:_delivery_id",
            Args::new([delivery_id.clone()]),
        )
        .await?;
        let scope_1 = call(
            world,
            "bots.live_delivery:_locked",
            Args::new([profile_home.clone()]),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let root = entered_3;
            let path = op(world, Op::Div, &root, &{
                let mut shown_4 = String::new();
                shown_4 += &shown(world, &key, ' ', "").await?;
                shown_4.push_str(".json");
                Val::from(shown_4)
            })
            .await?;
            let record = call(world, "bots.live_delivery:_read", Args::new([path.clone()])).await?;
            if record.is_none()
                || (!equal(
                    world,
                    &item(world, &record, &text("status")).await?,
                    &text("queued"),
                )
                .await?)
                || world
                    .is_true(
                        &world
                            .call(&record, "get", Args::new([text("admission_id")]))
                            .await?,
                    )
                    .await?
            {
                return Ok(Flow::Return(record.clone()));
            }
            world
                .call(
                    &record,
                    "update",
                    Args::default()
                        .with("status", text("cancelled"))
                        .with("reply", text(""))
                        .with("error", error.clone())
                        .with("reason", reason.clone())
                        .with(
                            "completed_at",
                            call(world, "time:time_ns", Args::default()).await?,
                        ),
                )
                .await?;
            call(
                world,
                "bots.live_delivery:_write",
                Args::new([path.clone(), record.clone()]),
            )
            .await?;
            return Ok(Flow::Return(record.clone()));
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

/// `bots.live_delivery:await_delivery`
fn await_delivery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_home = locals.take("profile_home");
        let delivery_id = locals.take("delivery_id");
        let timeout = locals.take("timeout");
        let should_stop = locals.take("should_stop");
        let deadline = if timeout.is_none() {
            Val::None
        } else {
            op(
                world,
                Op::Add,
                &call(world, "time:monotonic", Args::default()).await?,
                &timeout,
            )
            .await?
        };
        loop {
            let record = call(
                world,
                "bots.live_delivery:_poll_receipt",
                Args::new([profile_home.clone(), delivery_id.clone()]),
            )
            .await?;
            if record.is_none()
                || (!contains(
                    world,
                    &world.look_up("bots.live_delivery:_PENDING").await?,
                    &item(world, &record, &text("status")).await?,
                )
                .await?)
            {
                return Ok(record.clone());
            }
            if !should_stop.is_none()
                && world
                    .is_true(
                        &world
                            .call(&should_stop, "__call__", Args::default())
                            .await?,
                    )
                    .await?
            {
                return Ok(record.clone());
            }
            let remaining = if deadline.is_none() {
                Val::None
            } else {
                op(
                    world,
                    Op::Sub,
                    &deadline,
                    &call(world, "time:monotonic", Args::default()).await?,
                )
                .await?
            };
            if !remaining.is_none()
                && (ordered(world, &remaining, &Val::Int(0), std::cmp::Ordering::is_le).await?)
            {
                return Ok(record.clone());
            }
            call(
                world,
                "time:sleep",
                Args::new([if remaining.is_none() {
                    world.look_up("bots.live_delivery:_POLL_SECONDS").await?
                } else {
                    call(
                        world,
                        "builtins:min",
                        Args::new([
                            world.look_up("bots.live_delivery:_POLL_SECONDS").await?,
                            remaining.clone(),
                        ]),
                    )
                    .await?
                }]),
            )
            .await?;
        }
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "bots.live_delivery:owner_holds_delivery",
        owner_holds_delivery
    ),
    code!(
        "bots.live_delivery:cancel_queued_delivery",
        cancel_queued_delivery
    ),
    code!("bots.live_delivery:await_delivery", await_delivery),
];
