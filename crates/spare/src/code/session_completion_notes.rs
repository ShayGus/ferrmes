//! `gateway.session_completion_notes` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_completion_notes:_producer`
fn producer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let identity = locals.take("identity");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                item(
                    world,
                    &call(world, "json:loads", Args::new([identity.clone()])).await?,
                    &Val::Int(0),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:TypeError")?,
                    world.name("builtins:IndexError")?,
                    world.name("builtins:KeyError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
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

/// `gateway.session_completion_notes:_noted_descriptor`
fn noted_descriptor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let payload = world
            .call(
                &{
                    let first_1 = row.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        NewDict::default().done()
                    }
                },
                "get",
                Args::new([text("payload"), NewDict::default().done()]),
            )
            .await?;
        let local = world
            .call(&payload, "get", Args::new([text("local_automation_v1")]))
            .await?;
        if !local.is_none() {
            return Ok(
                if contains(
                    world,
                    &op(
                        world,
                        Op::Or,
                        &world
                            .look_up("gateway.session_completion_notes:_NOTED_PRODUCERS")
                            .await?,
                        &world
                            .look_up("gateway.session_completion_notes:_ALWAYS_NOTED")
                            .await?,
                    )
                    .await?,
                    &call(
                        world,
                        "gateway.session_completion_notes:_producer",
                        Args::new([item(world, &local, &text("identity")).await?]),
                    )
                    .await?,
                )
                .await?
                {
                    local.clone()
                } else {
                    Val::None
                },
            );
        }
        let native = world
            .call(
                &{
                    let first_2 = world
                        .call(&payload, "get", Args::new([text("native_text_v1")]))
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        NewDict::default().done()
                    }
                },
                "get",
                Args::new([text("automation")]),
            )
            .await?;
        Ok(
            if !native.is_none()
                && (contains(
                    world,
                    &world
                        .look_up("gateway.session_completion_notes:_NATIVE_NOTED")
                        .await?,
                    &call(
                        world,
                        "gateway.session_completion_notes:_producer",
                        Args::new([item(world, &native, &text("identity")).await?]),
                    )
                    .await?,
                )
                .await?)
            {
                native.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `gateway.session_completion_notes:noted_completion`
fn noted_completion(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        Ok(Val::Bool(
            !call(
                world,
                "gateway.session_completion_notes:_noted_descriptor",
                Args::new([row.clone()]),
            )
            .await?
            .is_none(),
        ))
    })
}

/// `gateway.session_completion_notes:_wakes_unviewed_parent`
fn wakes_unviewed_parent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let session_id = locals.take("session_id");
        let live = locals.take("live");
        let descriptor = locals.take("descriptor");
        let failed = world
            .call(&descriptor, "get", Args::new([text("wakes_parent")]))
            .await?;
        if !(world.is_true(&failed).await?
            || world
                .is_true(
                    &world
                        .call(&descriptor, "get", Args::new([text("resumes_parent")]))
                        .await?,
                )
                .await?)
            || world
                .is_true(
                    &call(
                        world,
                        "gateway.session_completion_notes:_closed_by_user",
                        Args::new([authority.clone(), session_id.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        if !world.is_true(&failed).await? {
            return Ok(Val::Bool(true));
        }
        if ordered(
            world,
            &world.get(&live, "unattended_wakes").await?,
            &world
                .look_up("gateway.session_completion_notes:UNATTENDED_WAKE_LIMIT")
                .await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let own_1 = live.clone();
        let new = change(
            world,
            Op::Add,
            &world.get(&own_1, "unattended_wakes").await?,
            &Val::Int(1),
        )
        .await?;
        world.set(&own_1, "unattended_wakes", new).await?;
        Ok(Val::Bool(true))
    })
}

pub(super) static NAMES: Names = &[
    code!("gateway.session_completion_notes:_producer", producer),
    code!(
        "gateway.session_completion_notes:_noted_descriptor",
        noted_descriptor
    ),
    code!(
        "gateway.session_completion_notes:noted_completion",
        noted_completion
    ),
    code!(
        "gateway.session_completion_notes:_wakes_unviewed_parent",
        wakes_unviewed_parent
    ),
];
