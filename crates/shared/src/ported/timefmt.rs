//! `hermes_cli.timefmt` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.timefmt:coerce_epoch`
fn coerce_epoch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let session_id = locals.take("session_id");
        let field = locals.take("field");
        if value.is_none() || (equal(world, &value, &text("")).await?) {
            return Ok(Val::None);
        }
        let mut ts = Val::None;
        let mut done_1 = block(async {
            ts = if world
                .is_instance(&value, &world.look_up("hermes_cli.timefmt:datetime").await?)
                .await?
            {
                call(
                    world,
                    "builtins:float",
                    Args::new([world.call(&value, "timestamp", Args::default()).await?]),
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
                    ts = world.look_up("math:nan").await?;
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
        if !('compare: {
            let side_6 = world.look_up("hermes_cli.timefmt:EPOCH_MIN").await?;
            let side_4 = ts.clone();
            if !(ordered(world, &side_6, &side_4, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_5 = world.look_up("hermes_cli.timefmt:EPOCH_MAX").await?;
            if !(ordered(world, &side_4, &side_5, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            true
        }) {
            world
                .call(
                    &world.look_up("hermes_cli.timefmt:logger").await?,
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
        Ok(ts.clone())
    })
}

/// `hermes_cli.timefmt:relative_time`
fn relative_time(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut ts = locals.take("ts");
        let session_id = locals.take("session_id");
        if !world.is_true(&ts).await?
            || ({
                ts = call(
                    world,
                    "hermes_cli.timefmt:coerce_epoch",
                    Args::new([ts.clone()])
                        .with("session_id", session_id.clone())
                        .with("field", text("last_active")),
                )
                .await?;
                ts.clone()
            }
            .is_none())
        {
            return Ok(text("?"));
        }
        let delta = op(
            world,
            Op::Sub,
            &call(world, "time:time", Args::default()).await?,
            &ts,
        )
        .await?;
        if ordered(world, &delta, &Val::Int(60), std::cmp::Ordering::is_lt).await? {
            return Ok(text("just now"));
        }
        if ordered(world, &delta, &Val::Int(3600), std::cmp::Ordering::is_lt).await? {
            return Ok({
                let mut shown_1 = String::new();
                shown_1 += &shown(
                    world,
                    &call(
                        world,
                        "builtins:int",
                        Args::new([op(world, Op::Div, &delta, &Val::Int(60)).await?]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str("m ago");
                Val::from(shown_1)
            });
        }
        if ordered(world, &delta, &Val::Int(86_400), std::cmp::Ordering::is_lt).await? {
            return Ok({
                let mut shown_2 = String::new();
                shown_2 += &shown(
                    world,
                    &call(
                        world,
                        "builtins:int",
                        Args::new([op(world, Op::Div, &delta, &Val::Int(3600)).await?]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2.push_str("h ago");
                Val::from(shown_2)
            });
        }
        if ordered(world, &delta, &Val::Int(172_800), std::cmp::Ordering::is_lt).await? {
            return Ok(text("yesterday"));
        }
        if ordered(world, &delta, &Val::Int(604_800), std::cmp::Ordering::is_lt).await? {
            return Ok({
                let mut shown_3 = String::new();
                shown_3 += &shown(
                    world,
                    &call(
                        world,
                        "builtins:int",
                        Args::new([op(world, Op::Div, &delta, &Val::Int(86_400)).await?]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_3.push_str("d ago");
                Val::from(shown_3)
            });
        }
        world
            .call(
                &world
                    .call(
                        &world.look_up("hermes_cli.timefmt:datetime").await?,
                        "fromtimestamp",
                        Args::new([ts.clone()]),
                    )
                    .await?,
                "strftime",
                Args::new([text("%Y-%m-%d")]),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.timefmt:coerce_epoch", coerce_epoch),
    code!("hermes_cli.timefmt:relative_time", relative_time),
];
