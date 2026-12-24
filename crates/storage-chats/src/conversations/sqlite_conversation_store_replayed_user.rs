//! `persistence.sqlite.conversation._store.replayed_user` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.replayed_user:_canonical_replayed_user_content`
fn canonical_replayed_user_content(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        if !equal(
            world,
            &world.call(&msg, "get", Args::new([text("role")])).await?,
            &text("user"),
        )
        .await?
        {
            return Ok(Val::tuple([Val::None, Val::Bool(false)]));
        }
        let mut steer = Val::None;
        if !{
            steer = call(
                world,
                "persistence.sqlite.conversation._store.replayed_user:sidecar_steer_text",
                Args::new([msg.clone()]),
            )
            .await?;
            steer.clone()
        }
        .is_none()
        {
            return Ok(Val::tuple([steer.clone(), Val::Bool(false)]));
        }
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.conversation._store.replayed_user:split_user_originated_turn",
                Args::new([msg.clone()]),
            )
            .await?,
        )
        .await?;
        let handoff = part_1;
        let live_view = part_2;
        let is_composite = Val::Bool(!handoff.is_none() && !live_view.is_none());
        Ok(Val::tuple([
            if world.is_true(&is_composite).await? {
                world
                    .call(&live_view, "get", Args::new([text("content")]))
                    .await?
            } else {
                world
                    .call(&msg, "get", Args::new([text("content")]))
                    .await?
            },
            is_composite.clone(),
        ]))
    })
}

/// `persistence.sqlite.conversation._store.replayed_user:_exact_replayed_user_clone_key`
fn exact_replayed_user_clone_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let timestamp = locals.take("timestamp");
        let content = locals.take("content");
        if timestamp.is_none()
            || (contains(
                world,
                &Val::tuple([Val::None, text(""), list(vec![])]),
                &content,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::tuple([
                timestamp.clone(),
                call(
                    world,
                    "json:dumps",
                    Args::new([content.clone()])
                        .with("ensure_ascii", Val::Bool(false))
                        .with("sort_keys", Val::Bool(true))
                        .with("separators", Val::tuple([text(","), text(":")])),
                )
                .await?,
            ])));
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
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.replayed_user:_find_duplicate_replayed_user_message`
fn find_duplicate_replayed_user_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let messages = locals.take("messages");
        let msg = locals.take("msg");
        if !equal(
            world,
            &world.call(&msg, "get", Args::new([text("role")])).await?,
            &text("user"),
        )
        .await?
        {
            return Ok(Val::None);
        }
        let canonical = world.look_up("persistence.sqlite.conversation._store.replayed_user:_canonical_replayed_user_content").await?;
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(&canonical, "__call__", Args::new([msg.clone()]))
                .await?,
        )
        .await?;
        let content = part_1;
        let prefer_current = part_2;
        if contains(
            world,
            &Val::tuple([Val::None, text(""), list(vec![])]),
            &content,
        )
        .await?
        {
            return Ok(Val::None);
        }
        let mut prev_content = Val::None;
        let mut prev_is_composite = Val::None;
        let mut each_3 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([
                    op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:len", Args::new([messages.clone()])).await?,
                        &Val::Int(1),
                    )
                    .await?,
                    Val::Int(-1),
                    Val::Int(-1),
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let index = thing_4;
            let prev = item(world, &messages, &index).await?;
            if equal(
                world,
                &world.call(&prev, "get", Args::new([text("role")])).await?,
                &text("user"),
            )
            .await?
            {
                let [part_5, part_6] = unpack(
                    world,
                    &world
                        .call(&canonical, "__call__", Args::new([prev.clone()]))
                        .await?,
                )
                .await?;
                prev_content = part_5;
                prev_is_composite = part_6;
                if (equal(world, &prev_content, &content).await?)
                    && (world.is_true(&prefer_current).await?
                        || world.is_true(&prev_is_composite).await?
                        || world
                            .is_instance(&content, &world.name("builtins:str")?)
                            .await?)
                {
                    return Ok(Val::tuple([index.clone(), prefer_current.clone()]));
                }
            } else if (equal(
                world,
                &world.call(&prev, "get", Args::new([text("role")])).await?,
                &text("assistant"),
            )
            .await?)
                && (world
                    .is_true(
                        &world
                            .call(&prev, "get", Args::new([text("content")]))
                            .await?,
                    )
                    .await?
                    || world
                        .is_true(
                            &world
                                .call(&prev, "get", Args::new([text("tool_calls")]))
                                .await?,
                        )
                        .await?)
            {
                return Ok(Val::None);
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.replayed_user:ReplayUserIndex.__init__`
fn replay_user_index_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.set(&this, "exact", NewDict::default().done()).await?;
        world
            .set(
                &this,
                "recent",
                call(world, "builtins:set", Args::default()).await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.replayed_user:ReplayUserIndex.skip`
fn replay_user_index_skip(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let messages = locals.take("messages");
        let msg = locals.take("msg");
        if !equal(
            world,
            &world.call(&msg, "get", Args::new([text("role")])).await?,
            &text("user"),
        )
        .await?
        {
            if (equal(
                world,
                &world.call(&msg, "get", Args::new([text("role")])).await?,
                &text("assistant"),
            )
            .await?)
                && (world
                    .is_true(
                        &world
                            .call(&msg, "get", Args::new([text("content")]))
                            .await?,
                    )
                    .await?
                    || world
                        .is_true(
                            &world
                                .call(&msg, "get", Args::new([text("tool_calls")]))
                                .await?,
                        )
                        .await?)
            {
                world
                    .call(&world.get(&this, "recent").await?, "clear", Args::default())
                    .await?;
            }
            return Ok(Val::Bool(false));
        }
        let [part_1, part_2] = unpack(world, &call(world, "persistence.sqlite.conversation._store.replayed_user:_canonical_replayed_user_content", Args::new([msg.clone()])).await?).await?;
        let content = part_1;
        let _unused = part_2;
        let key = call(
            world,
            "persistence.sqlite.conversation._store.replayed_user:_exact_replayed_user_clone_key",
            Args::new([
                world
                    .call(&msg, "get", Args::new([text("timestamp")]))
                    .await?,
                content.clone(),
            ]),
        )
        .await?;
        let mut previous = if !key.is_none() {
            world
                .call(
                    &world.get(&this, "exact").await?,
                    "get",
                    Args::new([key.clone()]),
                )
                .await?
        } else {
            Val::None
        };
        if !previous.is_none() {
            let mut each_3 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([messages.clone()])).await?,
            )
            .await?;
            let is_ended_8 = 'whole_7: {
                while let Some(thing_4) = each_3.next(world).await? {
                    let [part_5, part_6] = unpack(world, &thing_4).await?;
                    let i = part_5;
                    let candidate = part_6;
                    if is_same(&candidate, &previous) {
                        world.call(&messages, "pop", Args::new([i.clone()])).await?;
                        break 'whole_7 false;
                    }
                }
                true
            };
            if is_ended_8 {
                previous = Val::None;
            }
        }
        if previous.is_none()
            && (!(world
                .is_instance(&content, &world.name("builtins:str")?)
                .await?)
                || (contains(world, &world.get(&this, "recent").await?, &content).await?))
        {
            let duplicate = call(world, "persistence.sqlite.conversation._store.replayed_user:_find_duplicate_replayed_user_message", Args::new([messages.clone(), msg.clone()])).await?;
            if !duplicate.is_none() {
                let [part_9, part_10] = unpack(world, &duplicate).await?;
                let index = part_9;
                let prefer_current = part_10;
                if !world.is_true(&prefer_current).await? {
                    return Ok(Val::Bool(true));
                }
                world
                    .call(&messages, "pop", Args::new([index.clone()]))
                    .await?;
            }
        }
        if world
            .is_instance(&content, &world.name("builtins:str")?)
            .await?
        {
            world
                .call(
                    &world.get(&this, "recent").await?,
                    "add",
                    Args::new([content.clone()]),
                )
                .await?;
        }
        if !key.is_none() {
            let new_11 = msg.clone();
            put_item(world, &world.get(&this, "exact").await?, &key, new_11).await?;
        }
        Ok(Val::Bool(false))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.replayed_user:_canonical_replayed_user_content",
        canonical_replayed_user_content
    ),
    code!(
        "persistence.sqlite.conversation._store.replayed_user:_exact_replayed_user_clone_key",
        exact_replayed_user_clone_key
    ),
    code!(
        "persistence.sqlite.conversation._store.replayed_user:_find_duplicate_replayed_user_message",
        find_duplicate_replayed_user_message
    ),
    code!(
        "persistence.sqlite.conversation._store.replayed_user:ReplayUserIndex.__init__",
        replay_user_index_init
    ),
    code!(
        "persistence.sqlite.conversation._store.replayed_user:ReplayUserIndex.skip",
        replay_user_index_skip
    ),
];
