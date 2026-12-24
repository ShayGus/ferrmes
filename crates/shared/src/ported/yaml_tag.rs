//! `ruamel.yaml.tag` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `ruamel.yaml.tag:Tag.__init__`
fn tag_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let handle = locals.take("handle");
        let suffix = locals.take("suffix");
        let handles = locals.take("handles");
        world.set(&this, "handle", handle.clone()).await?;
        world.set(&this, "suffix", suffix.clone()).await?;
        world.set(&this, "handles", handles.clone()).await?;
        world.set(&this, "_transform_type", Val::None).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.tag:Tag.__repr__`
fn tag_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &world.get(&this, "__class__.__name__").await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("(");
            shown_1 += &shown(world, &world.get(&this, "trval").await?, 'r', "").await?;
            shown_1.push_str(")");
            Val::from(shown_1)
        })
    })
}

/// `ruamel.yaml.tag:Tag.__str__`
fn tag_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &world.get(&this, "trval").await?, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `ruamel.yaml.tag:Tag.__hash__`
fn tag_hash(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut done_1 = block(async {
            return Ok(Flow::Return(world.get(&this, "_hash_id").await?));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async {
                    let value_3 = call(
                        world,
                        "builtins:hash",
                        Args::new([Val::tuple([
                            world.get(&this, "handle").await?,
                            world.get(&this, "suffix").await?,
                        ])]),
                    )
                    .await?;
                    world.set(&this, "_hash_id", value_3.clone()).await?;
                    let res = value_3.clone();
                    return Ok(Flow::Return(res.clone()));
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

/// `ruamel.yaml.tag:Tag.__eq__`
fn tag_eq(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let other = locals.take("other");
        if world
            .is_instance(&other, &world.name("builtins:str")?)
            .await?
        {
            return Ok(Val::Bool(
                equal(world, &world.get(&this, "trval").await?, &other).await?,
            ));
        }
        call(
            world,
            "builtins:bool",
            Args::new([Val::Bool(
                equal(
                    world,
                    &world.get(&this, "trval").await?,
                    &world.get(&other, "trval").await?,
                )
                .await?,
            )]),
        )
        .await
    })
}

/// `ruamel.yaml.tag:Tag.startswith`
fn tag_startswith(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let x = locals.take("x");
        if !world.get(&this, "trval").await?.is_none() {
            return world
                .call(
                    &world.get(&this, "trval").await?,
                    "startswith",
                    Args::new([x.clone()]),
                )
                .await;
        }
        Ok(Val::Bool(false))
    })
}

/// `ruamel.yaml.tag:Tag.trval`
fn tag_trval(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut done_1 = block(async {
            return Ok(Flow::Return(world.get(&this, "_trval").await?));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if world.get(&this, "handle").await?.is_none() {
            world
                .set(
                    &this,
                    "_trval",
                    world.get(&this, "uri_decoded_suffix").await?,
                )
                .await?;
            return world.get(&this, "_trval").await;
        }
        if !(!world.get(&this, "_transform_type").await?.is_none()) {
            return Err(raised(
                world,
                &call(world, "builtins:AssertionError", Args::default()).await?,
            )
            .await);
        }
        if !(world
            .is_true(&world.get(&this, "_transform_type").await?)
            .await?)
        {
            world
                .set(
                    &this,
                    "_trval",
                    op(
                        world,
                        Op::Add,
                        &item(
                            world,
                            &world.get(&this, "handles").await?,
                            &world.get(&this, "handle").await?,
                        )
                        .await?,
                        &world.get(&this, "uri_decoded_suffix").await?,
                    )
                    .await?,
                )
                .await?;
            return world.get(&this, "_trval").await;
        }
        if (equal(world, &world.get(&this, "handle").await?, &text("!!")).await?)
            && (contains(
                world,
                &Val::tuple([
                    text("null"),
                    text("bool"),
                    text("int"),
                    text("float"),
                    text("binary"),
                    text("timestamp"),
                    text("omap"),
                    text("pairs"),
                    text("set"),
                    text("str"),
                    text("seq"),
                    text("map"),
                ]),
                &world.get(&this, "suffix").await?,
            )
            .await?)
        {
            world
                .set(
                    &this,
                    "_trval",
                    op(
                        world,
                        Op::Add,
                        &item(
                            world,
                            &world.get(&this, "handles").await?,
                            &world.get(&this, "handle").await?,
                        )
                        .await?,
                        &world.get(&this, "uri_decoded_suffix").await?,
                    )
                    .await?,
                )
                .await?;
        } else {
            world
                .set(
                    &this,
                    "_trval",
                    op(
                        world,
                        Op::Add,
                        &item(
                            world,
                            &world.get(&this, "handles").await?,
                            &world.get(&this, "handle").await?,
                        )
                        .await?,
                        &world.get(&this, "uri_decoded_suffix").await?,
                    )
                    .await?,
                )
                .await?;
        }
        world.get(&this, "_trval").await
    })
}

/// `ruamel.yaml.tag:Tag.uri_decoded_suffix`
fn tag_uri_decoded_suffix(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut done_1 = block(async {
            return Ok(Flow::Return(world.get(&this, "_uri_decoded_suffix").await?));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if world.get(&this, "suffix").await?.is_none() {
            world.set(&this, "_uri_decoded_suffix", Val::None).await?;
            return Ok(Val::None);
        }
        let mut res = text("");
        let mut idx = Val::Int(0);
        while ordered(
            world,
            &idx,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "suffix").await?]),
            )
            .await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let ch = item(world, &world.get(&this, "suffix").await?, &idx).await?;
            idx = change(world, Op::Add, &idx, &Val::Int(1)).await?;
            if !equal(world, &ch, &text("%")).await? {
                res = change(world, Op::Add, &res, &ch).await?;
            } else {
                res = change(
                    world,
                    Op::Add,
                    &res,
                    &call(
                        world,
                        "builtins:chr",
                        Args::new([call(
                            world,
                            "builtins:int",
                            Args::new([
                                item(
                                    world,
                                    &world.get(&this, "suffix").await?,
                                    &slice(
                                        world,
                                        idx.clone(),
                                        op(world, Op::Add, &idx, &Val::Int(2)).await?,
                                        Val::None,
                                    )
                                    .await?,
                                )
                                .await?,
                                Val::Int(16),
                            ]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?;
                idx = change(world, Op::Add, &idx, &Val::Int(2)).await?;
            }
        }
        world.set(&this, "_uri_decoded_suffix", res.clone()).await?;
        Ok(res.clone())
    })
}

/// `ruamel.yaml.tag:Tag.select_transform`
fn tag_select_transform(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let val = locals.take("val");
        if !(world.get(&this, "_transform_type").await?.is_none()) {
            return Err(raised(
                world,
                &call(world, "builtins:AssertionError", Args::default()).await?,
            )
            .await);
        }
        world.set(&this, "_transform_type", val.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.tag:Tag.check_handle`
fn tag_check_handle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.get(&this, "handle").await?.is_none() {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            !contains(
                world,
                &world.get(&this, "handles").await?,
                &world.get(&this, "handle").await?,
            )
            .await?,
        ))
    })
}

pub(super) static NAMES: Names = &[
    code!("ruamel.yaml.tag:Tag.__init__", tag_init),
    code!("ruamel.yaml.tag:Tag.__repr__", tag_repr),
    code!("ruamel.yaml.tag:Tag.__str__", tag_str),
    code!("ruamel.yaml.tag:Tag.__hash__", tag_hash),
    code!("ruamel.yaml.tag:Tag.__eq__", tag_eq),
    code!("ruamel.yaml.tag:Tag.startswith", tag_startswith),
    code!("ruamel.yaml.tag:Tag.trval", tag_trval),
    code!(
        "ruamel.yaml.tag:Tag.uri_decoded_suffix",
        tag_uri_decoded_suffix
    ),
    code!("ruamel.yaml.tag:Tag.select_transform", tag_select_transform),
    code!("ruamel.yaml.tag:Tag.check_handle", tag_check_handle),
];
