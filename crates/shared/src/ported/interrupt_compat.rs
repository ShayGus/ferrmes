//! `agent.interrupt_compat` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.interrupt_compat:_accepts_keyword`
fn accepts_keyword(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let callable_obj = locals.take("callable_obj");
        let name = locals.take("name");
        let mut parameters = Val::None;
        let mut done_1 = block(async {
            parameters = world
                .call(
                    &world
                        .get(
                            &call(
                                world,
                                "inspect:signature",
                                Args::new([callable_obj.clone()]),
                            )
                            .await?,
                            "parameters",
                        )
                        .await?,
                    "values",
                    Args::default(),
                )
                .await?;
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
        Ok(Val::Bool({
            let mut found_3 = false;
            let mut each_5 = Each::of(world, &parameters).await?;
            'search_4: while let Some(thing_6) = each_5.next(world).await? {
                let p = thing_6;
                if ((is_same(
                    &world.get(&p, "kind").await?,
                    &world.look_up("inspect:Parameter.VAR_KEYWORD").await?,
                )) || ((equal(world, &world.get(&p, "name").await?, &name).await?)
                    && (!is_same(
                        &world.get(&p, "kind").await?,
                        &world.look_up("inspect:Parameter.POSITIONAL_ONLY").await?,
                    ))))
                {
                    found_3 = true;
                    break 'search_4;
                }
            }
            found_3
        }))
    })
}

/// `agent.interrupt_compat:_accepts_message`
fn accepts_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let callable_obj = locals.take("callable_obj");
        let mut parameters = Val::None;
        let mut done_1 = block(async {
            parameters = world
                .call(
                    &world
                        .get(
                            &call(
                                world,
                                "inspect:signature",
                                Args::new([callable_obj.clone()]),
                            )
                            .await?,
                            "parameters",
                        )
                        .await?,
                    "values",
                    Args::default(),
                )
                .await?;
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
                    return Ok(Flow::Return(Val::Bool(true)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool({
            let mut found_3 = false;
            let mut each_5 = Each::of(world, &parameters).await?;
            'search_4: while let Some(thing_6) = each_5.next(world).await? {
                let p = thing_6;
                if (contains(
                    world,
                    &Val::tuple([
                        world.get(&p, "POSITIONAL_ONLY").await?,
                        world.get(&p, "POSITIONAL_OR_KEYWORD").await?,
                        world.get(&p, "VAR_POSITIONAL").await?,
                    ]),
                    &world.get(&p, "kind").await?,
                )
                .await?)
                {
                    found_3 = true;
                    break 'search_4;
                }
            }
            found_3
        }))
    })
}

/// `agent.interrupt_compat:request_hard_interrupt`
fn request_hard_interrupt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        let message = locals.take("message");
        let tool_reason = locals.take("tool_reason");
        let mut interrupt = Val::None;
        let mut done_1 = block(async {
            call(
                world,
                "inspect:getattr_static",
                Args::new([agent.clone(), text("hard_interrupt")]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async {
                    interrupt = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        } else if matches!(done_1, Ok(Flow::Next)) {
            done_1 = block(async {
                interrupt = call(
                    world,
                    "builtins:getattr",
                    Args::new([agent.clone(), text("hard_interrupt"), Val::None]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !(world
            .is_true(&call(world, "builtins:callable", Args::new([interrupt.clone()])).await?)
            .await?)
        {
            interrupt = call(
                world,
                "builtins:getattr",
                Args::new([agent.clone(), text("interrupt"), Val::None]),
            )
            .await?;
        }
        if !(world
            .is_true(&call(world, "builtins:callable", Args::new([interrupt.clone()])).await?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let kwargs = NewDict::default().done();
        if !tool_reason.is_none()
            && world
                .is_true(
                    &call(
                        world,
                        "agent.interrupt_compat:_accepts_keyword",
                        Args::new([interrupt.clone(), text("tool_reason")]),
                    )
                    .await?,
                )
                .await?
        {
            put_item(world, &kwargs, &text("tool_reason"), tool_reason.clone()).await?;
        }
        if message.is_none()
            || !(world
                .is_true(
                    &call(
                        world,
                        "agent.interrupt_compat:_accepts_message",
                        Args::new([interrupt.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            world
                .call(
                    &interrupt,
                    "__call__",
                    Args::default().all_named(&kwargs, world).await?,
                )
                .await?;
        } else {
            world
                .call(
                    &interrupt,
                    "__call__",
                    Args::new([message.clone()])
                        .all_named(&kwargs, world)
                        .await?,
                )
                .await?;
        }
        Ok(Val::Bool(true))
    })
}

pub(super) static NAMES: Names = &[
    code!("agent.interrupt_compat:_accepts_keyword", accepts_keyword),
    code!("agent.interrupt_compat:_accepts_message", accepts_message),
    code!(
        "agent.interrupt_compat:request_hard_interrupt",
        request_hard_interrupt
    ),
];
