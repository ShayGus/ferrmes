//! `persistence.core.conventions` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.core.conventions:ensure_utc`
fn ensure_utc(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if (world.get(&value, "tzinfo").await?.is_none())
            || (world
                .call(
                    &world.get(&value, "tzinfo").await?,
                    "utcoffset",
                    Args::new([value.clone()]),
                )
                .await?
                .is_none())
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "persistence timestamps must be timezone-aware; got a naive datetime",
                    )]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(
                &value,
                "astimezone",
                Args::new([world.look_up("persistence.core.conventions:UTC").await?]),
            )
            .await
    })
}

/// `persistence.core.conventions:_StoredInstant.timestamp`
fn stored_instant_timestamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:getattr",
            Args::new([
                this.clone(),
                text("_stored_epoch"),
                world
                    .call(
                        &call(
                            world,
                            "builtins:super",
                            Args::new([
                                world.class_value("persistence.core.conventions:_StoredInstant"),
                                this.clone(),
                            ]),
                        )
                        .await?,
                        "timestamp",
                        Args::default(),
                    )
                    .await?,
            ]),
        )
        .await
    })
}

/// `persistence.core.conventions:_StoredInstant.__reduce_ex__`
fn stored_instant_reduce_ex(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(Val::tuple([
            world
                .look_up("persistence.core.conventions:_instant_from_epoch")
                .await?,
            Val::tuple([world.call(&this, "timestamp", Args::default()).await?]),
        ]))
    })
}

/// `persistence.core.conventions:_instant_from_epoch`
fn instant_from_epoch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let epoch = locals.take("epoch");
        let instant = world
            .call(
                &world
                    .look_up("persistence.core.conventions:_StoredInstant")
                    .await?,
                "fromtimestamp",
                Args::new([epoch.clone()]).with(
                    "tz",
                    world.look_up("persistence.core.conventions:UTC").await?,
                ),
            )
            .await?;
        world
            .set(
                &instant,
                "_stored_epoch",
                if equal(world, &epoch, &Val::Float(0.0)).await? {
                    Val::Float(0.0)
                } else {
                    epoch.clone()
                },
            )
            .await?;
        Ok(instant.clone())
    })
}

/// `persistence.core.conventions:stored_instant`
fn stored_instant(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let session_id = locals.take("session_id");
        let field = locals.take("field");
        if value.is_none() || (equal(world, &value, &text("")).await?) {
            return Ok(Val::None);
        }
        let mut instant = Val::None;
        let mut epoch = Val::None;
        let mut done_1 = block(async {
            epoch = if world
                .is_instance(
                    &value,
                    &world
                        .look_up("persistence.core.conventions:datetime")
                        .await?,
                )
                .await?
            {
                world
                    .call(
                        &{
                            instant = call(
                                world,
                                "persistence.core.conventions:ensure_utc",
                                Args::new([value.clone()]),
                            )
                            .await?;
                            instant.clone()
                        },
                        "timestamp",
                        Args::default(),
                    )
                    .await?
            } else {
                call(world, "builtins:float", Args::new([value.clone()])).await?
            };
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
                    epoch = world.look_up("math:nan").await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        if !('compare: {
            let side_6 = world
                .look_up("persistence.core.conventions:_STORED_EPOCH_MIN")
                .await?;
            let side_4 = epoch.clone();
            if !(ordered(world, &side_6, &side_4, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_5 = world
                .look_up("persistence.core.conventions:_STORED_EPOCH_MAX")
                .await?;
            if !(ordered(world, &side_4, &side_5, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            true
        }) {
            world
                .call(
                    &world.look_up("persistence.core.conventions:logger").await?,
                    "warning",
                    Args::new([
                        text("Ignoring corrupt %s %r%s"),
                        field.clone(),
                        value.clone(),
                        if world.is_true(&session_id).await? {
                            {
                                let mut shown_3 = String::new();
                                shown_3.push_str(" on session ");
                                shown_3 += &shown(world, &session_id, ' ', "").await?;
                                Val::from(shown_3)
                            }
                        } else {
                            text("")
                        },
                    ]),
                )
                .await?;
            return Ok(Val::None);
        }
        Ok({
            let first_7 = instant.clone();
            if world.is_true(&first_7).await? {
                first_7
            } else {
                call(
                    world,
                    "persistence.core.conventions:_instant_from_epoch",
                    Args::new([epoch.clone()]),
                )
                .await?
            }
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("persistence.core.conventions:ensure_utc", ensure_utc),
    code!(
        "persistence.core.conventions:_StoredInstant.timestamp",
        stored_instant_timestamp
    ),
    code!(
        "persistence.core.conventions:_StoredInstant.__reduce_ex__",
        stored_instant_reduce_ex
    ),
    code!(
        "persistence.core.conventions:_instant_from_epoch",
        instant_from_epoch
    ),
    code!(
        "persistence.core.conventions:stored_instant",
        stored_instant
    ),
];
