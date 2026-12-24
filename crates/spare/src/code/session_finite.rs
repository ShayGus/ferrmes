//! `gateway.session_finite` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_finite:hermes_launched_turn`
fn hermes_launched_turn(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &world
                    .look_up("gateway.session_finite:_hermes_launched_turn")
                    .await?,
                "get",
                Args::default(),
            )
            .await
    })
}

/// `gateway.session_finite:hold_for_finite_turn`
fn hold_for_finite_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session = locals.take("session");
        let holds = world
            .call(
                &world
                    .look_up("gateway.session_finite:_finite_holds")
                    .await?,
                "get",
                Args::default(),
            )
            .await?;
        if holds.is_none() {
            return Ok(Val::Bool(false));
        }
        let scope_1 = world.look_up("gateway.session_finite:_holds_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if !(world.is_true(&world.get(&holds, "closed").await?).await?)
                && (!contains(
                    world,
                    &world.get(&holds, "ids").await?,
                    &world.get(&session, "id").await?,
                )
                .await?)
            {
                world
                    .call(
                        &world.get(&holds, "ids").await?,
                        "add",
                        Args::new([world.get(&session, "id").await?]),
                    )
                    .await?;
                let own_3 = world
                    .look_up("gateway.session_finite:_held_process_ids")
                    .await?;
                let index_4 = world.get(&session, "id").await?;
                let new = change(
                    world,
                    Op::Add,
                    &item(world, &own_3, &index_4).await?,
                    &Val::Int(1),
                )
                .await?;
                put_item(world, &own_3, &index_4, new).await?;
            }
            return Ok(Flow::Return(Val::Bool(
                !(world.is_true(&world.get(&holds, "closed").await?).await?)
                    && (contains(
                        world,
                        &world.get(&holds, "ids").await?,
                        &world.get(&session, "id").await?,
                    )
                    .await?),
            )));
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

/// `gateway.session_finite:admit_finite`
fn admit_finite(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let params = locals.take("params");
        let submitter = locals.take("submitter");
        if (contains(world, &params, &text("unattended")).await?)
            && ((!is_same(
                &call(
                    world,
                    "builtins:type",
                    Args::new([item(world, &params, &text("unattended")).await?]),
                )
                .await?,
                &world.name("builtins:bool")?,
            )) || (world
                .is_true(&item(world, &params, &text("unattended")).await?)
                .await?
                && (!matches!(
                    world
                        .call(&params, "get", Args::new([text("finite")]))
                        .await?,
                    Val::Bool(true)
                ))))
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_finite:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        if world
            .is_true(
                &world
                    .call(&params, "get", Args::new([text("unattended")]))
                    .await?,
            )
            .await?
            && !submitter.is_none()
            && !(world
                .is_true(
                    &call(
                        world,
                        "gateway.session_finite:_may_run_unattended",
                        Args::default().all(&submitter, world).await?,
                    )
                    .await?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_finite:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        if (contains(world, &params, &text("hermes_launched")).await?)
            && ((!is_same(
                &call(
                    world,
                    "builtins:type",
                    Args::new([item(world, &params, &text("hermes_launched")).await?]),
                )
                .await?,
                &world.name("builtins:bool")?,
            )) || (world
                .is_true(&item(world, &params, &text("hermes_launched")).await?)
                .await?
                && (!matches!(
                    world
                        .call(&params, "get", Args::new([text("finite")]))
                        .await?,
                    Val::Bool(true)
                ))))
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_finite:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        if !contains(world, &params, &text("finite")).await? {
            return Ok(NewDict::default().done());
        }
        if !is_same(
            &call(
                world,
                "builtins:type",
                Args::new([item(world, &params, &text("finite")).await?]),
            )
            .await?,
            &world.name("builtins:bool")?,
        ) {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_finite:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("finite"), item(world, &params, &text("finite")).await?);
            new_1
                .all(
                    &if world
                        .is_true(
                            &world
                                .call(&params, "get", Args::new([text("unattended")]))
                                .await?,
                        )
                        .await?
                    {
                        {
                            let new_2 = NewDict::default();
                            new_2.put(text("unattended"), Val::Bool(true));
                            new_2.done()
                        }
                    } else {
                        NewDict::default().done()
                    },
                    world,
                )
                .await?;
            new_1
                .all(
                    &if world
                        .is_true(
                            &world
                                .call(&params, "get", Args::new([text("hermes_launched")]))
                                .await?,
                        )
                        .await?
                    {
                        {
                            let new_3 = NewDict::default();
                            new_3.put(text("hermes_launched"), Val::Bool(true));
                            new_3.done()
                        }
                    } else {
                        NewDict::default().done()
                    },
                    world,
                )
                .await?;
            new_1.done()
        })
    })
}

/// `gateway.session_finite:_may_run_unattended`
fn may_run_unattended(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let ref_ = locals.take("ref");
        let policy_for_source = world
            .look_up("gateway.session_policy:policy_for_source")
            .await?;
        let source = world
            .get(
                &item(
                    world,
                    &world.get(&connection, "authority.sessions").await?,
                    &world.get(&ref_, "session_id").await?,
                )
                .await?,
                "source",
            )
            .await?;
        if !(world
            .is_true(&world.get(&connection, "native_owner").await?)
            .await?)
            || source.is_none()
            || (!equal(
                world,
                &world.get(&source, "user_id").await?,
                &world.get(&connection, "actor.subject").await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let policy = world
            .call(
                &policy_for_source,
                "__call__",
                Args::new([
                    world.get(&connection, "authority.runner").await?,
                    source.clone(),
                ]),
            )
            .await?;
        Ok(Val::Bool(
            !policy.is_none()
                && (equal(world, &world.get(&policy, "platform").await?, &text("cli")).await?),
        ))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "gateway.session_finite:hermes_launched_turn",
        hermes_launched_turn
    ),
    code!(
        "gateway.session_finite:hold_for_finite_turn",
        hold_for_finite_turn
    ),
    code!("gateway.session_finite:admit_finite", admit_finite),
    code!(
        "gateway.session_finite:_may_run_unattended",
        may_run_unattended
    ),
];
