//! `email.quoprimime` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `email.quoprimime:header_length`
fn header_length(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let bytearray = locals.take("bytearray");
        call(
            world,
            "builtins:sum",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &bytearray).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let octet = thing_3;
                    all_1.push(
                        call(
                            world,
                            "builtins:len",
                            Args::new([item(
                                world,
                                &world.look_up("email.quoprimime:_QUOPRI_HEADER_MAP").await?,
                                &octet,
                            )
                            .await?]),
                        )
                        .await?,
                    );
                }
                all_1
            })]),
        )
        .await
    })
}

/// `email.quoprimime:_max_append`
fn max_append(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let l = locals.take("L");
        let mut s = locals.take("s");
        let maxlen = locals.take("maxlen");
        let extra = locals.take("extra");
        if !(world.is_instance(&s, &world.name("builtins:str")?).await?) {
            s = call(world, "builtins:chr", Args::new([s.clone()])).await?;
        }
        if !world.is_true(&l).await? {
            world
                .call(
                    &l,
                    "append",
                    Args::new([world.call(&s, "lstrip", Args::default()).await?]),
                )
                .await?;
        } else if ordered(
            world,
            &op(
                world,
                Op::Add,
                &call(
                    world,
                    "builtins:len",
                    Args::new([item(world, &l, &Val::Int(-1)).await?]),
                )
                .await?,
                &call(world, "builtins:len", Args::new([s.clone()])).await?,
            )
            .await?,
            &maxlen,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            let own_1 = l.clone();
            let index_2 = Val::Int(-1);
            let new = change(
                world,
                Op::Add,
                &item(world, &own_1, &index_2).await?,
                &op(world, Op::Add, &extra, &s).await?,
            )
            .await?;
            put_item(world, &own_1, &index_2, new).await?;
        } else {
            world
                .call(
                    &l,
                    "append",
                    Args::new([world.call(&s, "lstrip", Args::default()).await?]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `email.quoprimime:unquote`
fn unquote(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        call(
            world,
            "builtins:chr",
            Args::new([call(
                world,
                "builtins:int",
                Args::new([
                    item(
                        world,
                        &s,
                        &slice(world, Val::Int(1), Val::Int(3), Val::None).await?,
                    )
                    .await?,
                    Val::Int(16),
                ]),
            )
            .await?]),
        )
        .await
    })
}

/// `email.quoprimime:quote`
fn quote(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let c = locals.take("c");
        item(
            world,
            &world.look_up("email.quoprimime:_QUOPRI_MAP").await?,
            &call(world, "builtins:ord", Args::new([c.clone()])).await?,
        )
        .await
    })
}

/// `email.quoprimime:body_encode`
fn body_encode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut body = locals.take("body");
        let maxlinelen = locals.take("maxlinelen");
        let eol = locals.take("eol");
        if ordered(world, &maxlinelen, &Val::Int(4), std::cmp::Ordering::is_lt).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("maxlinelen must be at least 4")]),
                )
                .await?,
            )
            .await);
        }
        if !world.is_true(&body).await? {
            return Ok(body.clone());
        }
        body = world
            .call(
                &body,
                "translate",
                Args::new([world
                    .look_up("email.quoprimime:_QUOPRI_BODY_ENCODE_MAP")
                    .await?]),
            )
            .await?;
        let soft_break = op(world, Op::Add, &text("="), &eol).await?;
        let maxlinelen1 = op(world, Op::Sub, &maxlinelen, &Val::Int(1)).await?;
        let encoded_body = list(vec![]);
        let append = world.get(&encoded_body, "append").await?;
        let mut stop = Val::None;
        let mut room = Val::None;
        let mut q = Val::None;
        let mut each_1 = Each::of(
            world,
            &world.call(&body, "splitlines", Args::default()).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let line = thing_2;
            let mut start = Val::Int(0);
            let laststart = op(
                world,
                Op::Sub,
                &op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:len", Args::new([line.clone()])).await?,
                    &Val::Int(1),
                )
                .await?,
                &maxlinelen,
            )
            .await?;
            while ordered(world, &start, &laststart, std::cmp::Ordering::is_le).await? {
                stop = op(world, Op::Add, &start, &maxlinelen1).await?;
                if equal(
                    world,
                    &item(
                        world,
                        &line,
                        &op(world, Op::Sub, &stop, &Val::Int(2)).await?,
                    )
                    .await?,
                    &text("="),
                )
                .await?
                {
                    world
                        .call(
                            &append,
                            "__call__",
                            Args::new([item(
                                world,
                                &line,
                                &slice(
                                    world,
                                    start.clone(),
                                    op(world, Op::Sub, &stop, &Val::Int(1)).await?,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?]),
                        )
                        .await?;
                    start = op(world, Op::Sub, &stop, &Val::Int(2)).await?;
                } else if equal(
                    world,
                    &item(
                        world,
                        &line,
                        &op(world, Op::Sub, &stop, &Val::Int(1)).await?,
                    )
                    .await?,
                    &text("="),
                )
                .await?
                {
                    world
                        .call(
                            &append,
                            "__call__",
                            Args::new([item(
                                world,
                                &line,
                                &slice(world, start.clone(), stop.clone(), Val::None).await?,
                            )
                            .await?]),
                        )
                        .await?;
                    start = op(world, Op::Sub, &stop, &Val::Int(1)).await?;
                } else {
                    world
                        .call(
                            &append,
                            "__call__",
                            Args::new([op(
                                world,
                                Op::Add,
                                &item(
                                    world,
                                    &line,
                                    &slice(world, start.clone(), stop.clone(), Val::None).await?,
                                )
                                .await?,
                                &text("="),
                            )
                            .await?]),
                        )
                        .await?;
                    start = stop.clone();
                }
            }
            if world.is_true(&line).await?
                && (contains(
                    world,
                    &text(" \t"),
                    &item(world, &line, &Val::Int(-1)).await?,
                )
                .await?)
            {
                room = op(world, Op::Sub, &start, &laststart).await?;
                if ordered(world, &room, &Val::Int(3), std::cmp::Ordering::is_ge).await? {
                    q = call(
                        world,
                        "email.quoprimime:quote",
                        Args::new([item(world, &line, &Val::Int(-1)).await?]),
                    )
                    .await?;
                } else if equal(world, &room, &Val::Int(2)).await? {
                    q = op(
                        world,
                        Op::Add,
                        &item(world, &line, &Val::Int(-1)).await?,
                        &soft_break,
                    )
                    .await?;
                } else {
                    q = op(
                        world,
                        Op::Add,
                        &soft_break,
                        &call(
                            world,
                            "email.quoprimime:quote",
                            Args::new([item(world, &line, &Val::Int(-1)).await?]),
                        )
                        .await?,
                    )
                    .await?;
                }
                world
                    .call(
                        &append,
                        "__call__",
                        Args::new([op(
                            world,
                            Op::Add,
                            &item(
                                world,
                                &line,
                                &slice(world, start.clone(), Val::Int(-1), Val::None).await?,
                            )
                            .await?,
                            &q,
                        )
                        .await?]),
                    )
                    .await?;
            } else {
                world
                    .call(
                        &append,
                        "__call__",
                        Args::new([item(
                            world,
                            &line,
                            &slice(world, start.clone(), Val::None, Val::None).await?,
                        )
                        .await?]),
                    )
                    .await?;
            }
        }
        if contains(
            world,
            &world.look_up("email.quoprimime:CRLF").await?,
            &item(world, &body, &Val::Int(-1)).await?,
        )
        .await?
        {
            world
                .call(&append, "__call__", Args::new([text("")]))
                .await?;
        }
        world
            .call(&eol, "join", Args::new([encoded_body.clone()]))
            .await
    })
}

/// `email.quoprimime:decode`
fn decode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let encoded = locals.take("encoded");
        let eol = locals.take("eol");
        if !world.is_true(&encoded).await? {
            return Ok(encoded.clone());
        }
        let mut decoded = text("");
        let mut c = Val::None;
        let mut each_1 = Each::of(
            world,
            &world.call(&encoded, "splitlines", Args::default()).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let mut line = thing_2;
            line = world.call(&line, "rstrip", Args::default()).await?;
            if !world.is_true(&line).await? {
                decoded = change(world, Op::Add, &decoded, &eol).await?;
                continue;
            }
            let mut i = Val::Int(0);
            let n = call(world, "builtins:len", Args::new([line.clone()])).await?;
            while ordered(world, &i, &n, std::cmp::Ordering::is_lt).await? {
                c = item(world, &line, &i).await?;
                if !equal(world, &c, &text("=")).await? {
                    decoded = change(world, Op::Add, &decoded, &c).await?;
                    i = change(world, Op::Add, &i, &Val::Int(1)).await?;
                } else if equal(world, &op(world, Op::Add, &i, &Val::Int(1)).await?, &n).await? {
                    i = change(world, Op::Add, &i, &Val::Int(1)).await?;
                    continue;
                } else if (ordered(
                    world,
                    &op(world, Op::Add, &i, &Val::Int(2)).await?,
                    &n,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
                    && (contains(
                        world,
                        &world.look_up("email.quoprimime:hexdigits").await?,
                        &item(world, &line, &op(world, Op::Add, &i, &Val::Int(1)).await?).await?,
                    )
                    .await?)
                    && (contains(
                        world,
                        &world.look_up("email.quoprimime:hexdigits").await?,
                        &item(world, &line, &op(world, Op::Add, &i, &Val::Int(2)).await?).await?,
                    )
                    .await?)
                {
                    decoded = change(
                        world,
                        Op::Add,
                        &decoded,
                        &call(
                            world,
                            "email.quoprimime:unquote",
                            Args::new([item(
                                world,
                                &line,
                                &slice(
                                    world,
                                    i.clone(),
                                    op(world, Op::Add, &i, &Val::Int(3)).await?,
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?]),
                        )
                        .await?,
                    )
                    .await?;
                    i = change(world, Op::Add, &i, &Val::Int(3)).await?;
                } else {
                    decoded = change(world, Op::Add, &decoded, &c).await?;
                    i = change(world, Op::Add, &i, &Val::Int(1)).await?;
                }
                if equal(world, &i, &n).await? {
                    decoded = change(world, Op::Add, &decoded, &eol).await?;
                }
            }
        }
        if (!contains(
            world,
            &text("\r\n"),
            &item(world, &encoded, &Val::Int(-1)).await?,
        )
        .await?)
            && world
                .is_true(
                    &world
                        .call(&decoded, "endswith", Args::new([eol.clone()]))
                        .await?,
                )
                .await?
        {
            decoded = item(
                world,
                &decoded,
                &slice(
                    world,
                    Val::None,
                    negative(
                        world,
                        &call(world, "builtins:len", Args::new([eol.clone()])).await?,
                    )
                    .await?,
                    Val::None,
                )
                .await?,
            )
            .await?;
        }
        Ok(decoded.clone())
    })
}

/// `email.quoprimime:_unquote_match`
fn unquote_match(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let match_ = locals.take("match");
        let s = world
            .call(&match_, "group", Args::new([Val::Int(0)]))
            .await?;
        call(world, "email.quoprimime:unquote", Args::new([s.clone()])).await
    })
}

/// `email.quoprimime:header_decode`
fn header_decode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut s = locals.take("s");
        s = world
            .call(&s, "replace", Args::new([text("_"), text(" ")]))
            .await?;
        call(
            world,
            "re:sub",
            Args::new([
                text("=[a-fA-F0-9]{2}"),
                world.look_up("email.quoprimime:_unquote_match").await?,
                s.clone(),
            ])
            .with("flags", world.look_up("re:ASCII").await?),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("email.quoprimime:header_length", header_length),
    code!("email.quoprimime:_max_append", max_append),
    code!("email.quoprimime:unquote", unquote),
    code!("email.quoprimime:quote", quote),
    code!("email.quoprimime:body_encode", body_encode),
    code!("email.quoprimime:decode", decode),
    code!("email.quoprimime:_unquote_match", unquote_match),
    code!("email.quoprimime:header_decode", header_decode),
];
