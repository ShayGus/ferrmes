//! `gateway.session_tool_events` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_tool_events:bounded_args`
fn bounded_args(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let encoded = call(
            world,
            "json:dumps",
            Args::new([args_.clone()])
                .with("ensure_ascii", Val::Bool(true))
                .with("default", world.name("builtins:str")?),
        )
        .await?;
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([encoded.clone()])).await?,
            &world
                .look_up("gateway.session_tool_events:MAX_TOOL_EVENT_CHARS")
                .await?,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok(args_.clone());
        }
        let result = NewDict::default().done();
        let mut remaining = op(
            world,
            Op::Floor,
            &world
                .look_up("gateway.session_tool_events:MAX_TOOL_EVENT_CHARS")
                .await?,
            &Val::Int(2),
        )
        .await?;
        let mut each_1 =
            Each::of(world, &world.call(&args_, "items", Args::default()).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let key = part_3;
            let value = part_4;
            if (ordered(world, &remaining, &Val::Int(0), std::cmp::Ordering::is_le).await?)
                || (ordered(
                    world,
                    &call(world, "builtins:len", Args::new([result.clone()])).await?,
                    &Val::Int(64),
                    std::cmp::Ordering::is_ge,
                )
                .await?)
            {
                break;
            }
            let name = item(
                world,
                &call(world, "builtins:str", Args::new([key.clone()])).await?,
                &slice(world, Val::None, Val::Int(256), Val::None).await?,
            )
            .await?;
            let mut text_ = if world
                .is_instance(&value, &world.name("builtins:str")?)
                .await?
            {
                value.clone()
            } else {
                call(
                    world,
                    "json:dumps",
                    Args::new([value.clone()])
                        .with("ensure_ascii", Val::Bool(true))
                        .with("default", world.name("builtins:str")?),
                )
                .await?
            };
            text_ = item(
                world,
                &text_,
                &slice(
                    world,
                    Val::None,
                    call(
                        world,
                        "builtins:min",
                        Args::new([Val::Int(4096), remaining.clone()]),
                    )
                    .await?,
                    Val::None,
                )
                .await?,
            )
            .await?;
            put_item(world, &result, &name, text_.clone()).await?;
            remaining = change(
                world,
                Op::Sub,
                &remaining,
                &call(
                    world,
                    "builtins:len",
                    Args::new([call(
                        world,
                        "json:dumps",
                        Args::new([list(vec![name.clone(), text_.clone()])])
                            .with("ensure_ascii", Val::Bool(true)),
                    )
                    .await?]),
                )
                .await?,
            )
            .await?;
        }
        Ok(result.clone())
    })
}

/// `gateway.session_tool_events:bounded_result`
fn bounded_result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let result = locals.take("result");
        let is_error = locals.take("is_error");
        let text_ = if world
            .is_instance(&result, &world.name("builtins:str")?)
            .await?
        {
            result.clone()
        } else {
            call(
                world,
                "json:dumps",
                Args::new([result.clone()])
                    .with("ensure_ascii", Val::Bool(true))
                    .with("default", world.name("builtins:str")?),
            )
            .await?
        };
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([text_.clone()])).await?,
            &world
                .look_up("gateway.session_tool_events:MAX_TOOL_EVENT_CHARS")
                .await?,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok(text_.clone());
        }
        call(
            world,
            "json:dumps",
            Args::new([{
                let new_1 = NewDict::default();
                new_1.put(
                    if world.is_true(&is_error).await? {
                        text("error")
                    } else {
                        text("output")
                    },
                    item(
                        world,
                        &text_,
                        &slice(
                            world,
                            Val::None,
                            op(
                                world,
                                Op::Floor,
                                &world
                                    .look_up("gateway.session_tool_events:MAX_TOOL_EVENT_CHARS")
                                    .await?,
                                &Val::Int(2),
                            )
                            .await?,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                );
                new_1.put(text("truncated"), Val::Bool(true));
                new_1.done()
            }]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("gateway.session_tool_events:bounded_args", bounded_args),
    code!("gateway.session_tool_events:bounded_result", bounded_result),
];
