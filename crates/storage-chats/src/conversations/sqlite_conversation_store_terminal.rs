//! `persistence.sqlite.conversation._store.terminal` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.terminal:encode_result`
fn encode_result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let result = locals.take("result");
        if !(world
            .is_instance(&result, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(result.clone());
        }
        if contains(
            world,
            &result,
            &world
                .look_up("persistence.sqlite.conversation._store.terminal:_STORED")
                .await?,
        )
        .await?
        {
            return Ok({
                let new_1 = NewDict::default();
                new_1.all(&result, world).await?;
                new_1.put(
                    world
                        .look_up("persistence.sqlite.conversation._store.terminal:_STORED")
                        .await?,
                    {
                        let new_2 = NewDict::default();
                        new_2.put(text("v"), Val::Int(1));
                        new_2.put(
                            text("raw"),
                            item(
                                world,
                                &result,
                                &world
                                    .look_up(
                                        "persistence.sqlite.conversation._store.terminal:_STORED",
                                    )
                                    .await?,
                            )
                            .await?,
                        );
                        new_2.done()
                    },
                );
                new_1.done()
            });
        }
        let value = world
            .call(&result, "get", Args::new([text("result")]))
            .await?;
        if !(world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?)
            || !(world
                .is_instance(
                    &world
                        .call(&value, "get", Args::new([text("messages")]))
                        .await?,
                    &world.name("builtins:list")?,
                )
                .await?)
        {
            return Ok(result.clone());
        }
        let [part_3, part_4] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&value, "get", Args::new([text("final_response")]))
                    .await?,
                call(
                    world,
                    "builtins:list",
                    Args::new([item(world, &value, &text("messages")).await?]),
                )
                .await?,
            ]),
        )
        .await?;
        let reply = part_3;
        let messages = part_4;
        let last = {
            let mut found_5 = None;
            let mut each_7 = Each::of(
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
            'search_6: while let Some(thing_8) = each_7.next(world).await? {
                let i = thing_8;
                if !(world
                    .is_instance(
                        &item(world, &messages, &i).await?,
                        &world.name("builtins:dict")?,
                    )
                    .await?
                    && (equal(
                        world,
                        &world
                            .call(
                                &item(world, &messages, &i).await?,
                                "get",
                                Args::new([text("role")]),
                            )
                            .await?,
                        &text("assistant"),
                    )
                    .await?))
                {
                    continue;
                }
                found_5 = Some(i.clone());
                break 'search_6;
            }
            match found_5 {
                Some(found_5) => found_5,
                None => Val::None,
            }
        };
        if !(world
            .is_instance(&reply, &world.name("builtins:str")?)
            .await?
            && world.is_true(&reply).await?
            && !last.is_none()
            && (equal(
                world,
                &world
                    .call(
                        &item(world, &messages, &last).await?,
                        "get",
                        Args::new([text("content")]),
                    )
                    .await?,
                &reply,
            )
            .await?))
        {
            return Ok(result.clone());
        }
        put_item(world, &messages, &last, {
            let new_9 = NewDict::default();
            new_9
                .all(&item(world, &messages, &last).await?, world)
                .await?;
            new_9.put(text("content"), Val::None);
            new_9.done()
        })
        .await?;
        Ok({
            let new_10 = NewDict::default();
            new_10.all(&result, world).await?;
            new_10.put(text("result"), {
                let new_11 = NewDict::default();
                new_11.all(&value, world).await?;
                new_11.put(text("messages"), messages.clone());
                new_11.done()
            });
            new_10.put(
                world
                    .look_up("persistence.sqlite.conversation._store.terminal:_STORED")
                    .await?,
                {
                    let new_12 = NewDict::default();
                    new_12.put(text("v"), Val::Int(1));
                    new_12.put(text("reply_ref"), last.clone());
                    new_12.done()
                },
            );
            new_10.done()
        })
    })
}

/// `persistence.sqlite.conversation._store.terminal:load_result`
fn load_result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let result = call(world, "json:loads", Args::new([text_.clone()])).await?;
        let mut envelope = Val::None;
        if !(world
            .is_instance(&result, &world.name("builtins:dict")?)
            .await?)
            || !(world
                .is_instance(
                    &{
                        envelope = world
                            .call(
                                &result,
                                "get",
                                Args::new([world
                                    .look_up(
                                        "persistence.sqlite.conversation._store.terminal:_STORED",
                                    )
                                    .await?]),
                            )
                            .await?;
                        envelope.clone()
                    },
                    &world.name("builtins:dict")?,
                )
                .await?)
        {
            return Ok(result.clone());
        }
        if (equal(
            world,
            &world.call(&envelope, "keys", Args::default()).await?,
            &set(world, vec![text("v"), text("raw")]).await?,
        )
        .await?)
            && (is_same(
                &call(
                    world,
                    "builtins:type",
                    Args::new([item(world, &envelope, &text("v")).await?]),
                )
                .await?,
                &world.name("builtins:int")?,
            ))
            && (equal(
                world,
                &item(world, &envelope, &text("v")).await?,
                &Val::Int(1),
            )
            .await?)
        {
            let new_1 = item(world, &envelope, &text("raw")).await?;
            put_item(
                world,
                &result,
                &world
                    .look_up("persistence.sqlite.conversation._store.terminal:_STORED")
                    .await?,
                new_1,
            )
            .await?;
            return Ok(result.clone());
        }
        let [part_2, part_3] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&result, "get", Args::new([text("result")]))
                    .await?,
                world
                    .call(&envelope, "get", Args::new([text("reply_ref")]))
                    .await?,
            ]),
        )
        .await?;
        let value = part_2;
        let ref_ = part_3;
        let messages = if world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&value, "get", Args::new([text("messages")]))
                .await?
        } else {
            Val::None
        };
        if !((equal(
            world,
            &world.call(&envelope, "keys", Args::default()).await?,
            &set(world, vec![text("v"), text("reply_ref")]).await?,
        )
        .await?)
            && (is_same(
                &call(
                    world,
                    "builtins:type",
                    Args::new([item(world, &envelope, &text("v")).await?]),
                )
                .await?,
                &world.name("builtins:int")?,
            ))
            && (equal(
                world,
                &item(world, &envelope, &text("v")).await?,
                &Val::Int(1),
            )
            .await?)
            && (is_same(
                &call(world, "builtins:type", Args::new([ref_.clone()])).await?,
                &world.name("builtins:int")?,
            ))
            && world
                .is_instance(&messages, &world.name("builtins:list")?)
                .await?
            && ('compare: {
                let side_6 = Val::Int(0);
                let side_4 = ref_.clone();
                if !(ordered(world, &side_6, &side_4, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_5 = call(world, "builtins:len", Args::new([messages.clone()])).await?;
                if !(ordered(world, &side_4, &side_5, std::cmp::Ordering::is_lt).await?) {
                    break 'compare false;
                }
                true
            })
            && world
                .is_instance(
                    &world
                        .call(&value, "get", Args::new([text("final_response")]))
                        .await?,
                    &world.name("builtins:str")?,
                )
                .await?
            && world
                .is_instance(
                    &item(world, &messages, &ref_).await?,
                    &world.name("builtins:dict")?,
                )
                .await?
            && (equal(
                world,
                &world
                    .call(
                        &item(world, &messages, &ref_).await?,
                        "get",
                        Args::new([text("role")]),
                    )
                    .await?,
                &text("assistant"),
            )
            .await?)
            && (world
                .call(
                    &item(world, &messages, &ref_).await?,
                    "get",
                    Args::new([text("content"), Val::Int(0)]),
                )
                .await?
                .is_none()))
        {
            return Ok(result.clone());
        }
        put_item(world, &messages, &ref_, {
            let new_7 = NewDict::default();
            let mut each_8 = Each::of(
                world,
                &world
                    .call(
                        &item(world, &messages, &ref_).await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let [part_10, part_11] = unpack(world, &thing_9).await?;
                let k = part_10;
                let v = part_11;
                new_7.put(
                    k.clone(),
                    if equal(world, &k, &text("content")).await? {
                        item(world, &value, &text("final_response")).await?
                    } else {
                        v.clone()
                    },
                );
            }
            new_7.done()
        })
        .await?;
        remove_item(
            world,
            &result,
            &world
                .look_up("persistence.sqlite.conversation._store.terminal:_STORED")
                .await?,
        )
        .await?;
        Ok(result.clone())
    })
}

/// `persistence.sqlite.conversation._store.terminal:identity_key`
fn identity_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let principal_id = locals.take("principal_id");
        let session_id = locals.take("session_id");
        let request_id = locals.take("request_id");
        op(
            world,
            Op::Add,
            &world
                .look_up("persistence.sqlite.conversation._store.terminal:IDENTITY_PREFIX")
                .await?,
            &call(
                world,
                "persistence.sqlite.conversation._store.terminal:admission_fingerprint",
                Args::default()
                    .with("canonical_target", session_id.clone())
                    .with("payload", {
                        let new_1 = NewDict::default();
                        new_1.put(text("principal"), principal_id.clone());
                        new_1.put(text("request"), request_id.clone());
                        new_1.done()
                    }),
            )
            .await?,
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.terminal:encode_result",
        encode_result
    ),
    code!(
        "persistence.sqlite.conversation._store.terminal:load_result",
        load_result
    ),
    code!(
        "persistence.sqlite.conversation._store.terminal:identity_key",
        identity_key
    ),
];
