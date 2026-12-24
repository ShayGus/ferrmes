//! `email._encoded_words` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `email._encoded_words:<lambda>:65`
fn lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        Ok(world
            .call(
                &world.name("builtins:bytes")?,
                "fromhex",
                Args::new([world
                    .call(
                        &world.call(&m, "group", Args::new([Val::Int(1)])).await?,
                        "decode",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?)
    })
}

/// `email._encoded_words:decode_q`
fn decode_q(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut encoded = locals.take("encoded");
        encoded = world
            .call(
                &encoded,
                "replace",
                Args::new([Val::from(vec![95]), Val::from(vec![32])]),
            )
            .await?;
        Ok(Val::tuple([
            call(
                world,
                "email._encoded_words:_q_byte_subber",
                Args::new([encoded.clone()]),
            )
            .await?,
            list(vec![]),
        ]))
    })
}

/// `email._encoded_words:_QByteMap.__missing__`
fn qbyte_map_missing(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        if contains(world, &world.get(&this, "safe").await?, &key).await? {
            put_item(
                world,
                &this,
                &key,
                call(world, "builtins:chr", Args::new([key.clone()])).await?,
            )
            .await?;
        } else {
            put_item(
                world,
                &this,
                &key,
                world
                    .call(&text("={:02X}"), "format", Args::new([key.clone()]))
                    .await?,
            )
            .await?;
        }
        item(world, &this, &key).await
    })
}

/// `email._encoded_words:encode_q`
fn encode_q(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let bstring = locals.take("bstring");
        world
            .call(
                &text(""),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &bstring).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let x = thing_3;
                        all_1.push(
                            item(
                                world,
                                &world.look_up("email._encoded_words:_q_byte_map").await?,
                                &x,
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

/// `email._encoded_words:len_q`
fn len_q(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let bstring = locals.take("bstring");
        call(
            world,
            "builtins:sum",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &bstring).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let x = thing_3;
                    all_1.push(
                        call(
                            world,
                            "builtins:len",
                            Args::new([item(
                                world,
                                &world.look_up("email._encoded_words:_q_byte_map").await?,
                                &x,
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

/// `email._encoded_words:decode_b`
fn decode_b(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let encoded = locals.take("encoded");
        let pad_err = op(
            world,
            Op::Mod,
            &call(world, "builtins:len", Args::new([encoded.clone()])).await?,
            &Val::Int(4),
        )
        .await?;
        let missing_padding = if world.is_true(&pad_err).await? {
            item(
                world,
                &Val::from(vec![61, 61, 61]),
                &slice(
                    world,
                    Val::None,
                    op(world, Op::Sub, &Val::Int(4), &pad_err).await?,
                    Val::None,
                )
                .await?,
            )
            .await?
        } else {
            Val::from(Vec::new())
        };
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::tuple([
                call(
                    world,
                    "base64:b64decode",
                    Args::new([op(world, Op::Add, &encoded, &missing_padding).await?])
                        .with("validate", Val::Bool(true)),
                )
                .await?,
                if world.is_true(&pad_err).await? {
                    list(vec![
                        call(
                            world,
                            "email.errors:InvalidBase64PaddingDefect",
                            Args::default(),
                        )
                        .await?,
                    ])
                } else {
                    list(vec![])
                },
            ])));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.look_up("binascii:Error").await?).await? {
                done_1 = block(async {
                    let mut done_3 = block(async {
                        return Ok(Flow::Return(Val::tuple([
                            call(
                                world,
                                "base64:b64decode",
                                Args::new([encoded.clone()]).with("validate", Val::Bool(false)),
                            )
                            .await?,
                            list(vec![
                                call(
                                    world,
                                    "email.errors:InvalidBase64CharactersDefect",
                                    Args::default(),
                                )
                                .await?,
                            ]),
                        ])));
                    })
                    .await;
                    if let Err(error_4) = &done_3 {
                        let error_4 = error_4.clone();
                        if takes(world, &error_4, &world.look_up("binascii:Error").await?).await? {
                            done_3 = block(async {
                                let mut done_5 = block(async {
                                    return Ok(Flow::Return(Val::tuple([
                                        call(
                                            world,
                                            "base64:b64decode",
                                            Args::new([op(
                                                world,
                                                Op::Add,
                                                &encoded,
                                                &Val::from(vec![61, 61]),
                                            )
                                            .await?])
                                            .with("validate", Val::Bool(false)),
                                        )
                                        .await?,
                                        list(vec![
                                            call(
                                                world,
                                                "email.errors:InvalidBase64CharactersDefect",
                                                Args::default(),
                                            )
                                            .await?,
                                            call(
                                                world,
                                                "email.errors:InvalidBase64PaddingDefect",
                                                Args::default(),
                                            )
                                            .await?,
                                        ]),
                                    ])));
                                })
                                .await;
                                if let Err(error_6) = &done_5 {
                                    let error_6 = error_6.clone();
                                    if takes(
                                        world,
                                        &error_6,
                                        &world.look_up("binascii:Error").await?,
                                    )
                                    .await?
                                    {
                                        done_5 = block(async {
                                            return Ok(Flow::Return(Val::tuple([
                                                encoded.clone(),
                                                list(vec![
                                                    call(
                                                        world,
                                                        "email.errors:InvalidBase64LengthDefect",
                                                        Args::default(),
                                                    )
                                                    .await?,
                                                ]),
                                            ])));
                                        })
                                        .await;
                                    }
                                }
                                match done_5? {
                                    flow @ Flow::Return(_) => return Ok(flow),
                                    Flow::Next | Flow::Break | Flow::Continue => {}
                                }
                                Ok(Flow::Next)
                            })
                            .await;
                        }
                    }
                    match done_3? {
                        flow @ Flow::Return(_) => return Ok(flow),
                        Flow::Next | Flow::Break | Flow::Continue => {}
                    }
                    Ok(Flow::Next)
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

/// `email._encoded_words:encode_b`
fn encode_b(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let bstring = locals.take("bstring");
        world
            .call(
                &call(world, "base64:b64encode", Args::new([bstring.clone()])).await?,
                "decode",
                Args::new([text("ascii")]),
            )
            .await
    })
}

/// `email._encoded_words:len_b`
fn len_b(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let bstring = locals.take("bstring");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "builtins:divmod",
                Args::new([
                    call(world, "builtins:len", Args::new([bstring.clone()])).await?,
                    Val::Int(3),
                ]),
            )
            .await?,
        )
        .await?;
        let groups_of_3 = part_1;
        let leftover = part_2;
        op(
            world,
            Op::Add,
            &op(world, Op::Mul, &groups_of_3, &Val::Int(4)).await?,
            &if world.is_true(&leftover).await? {
                Val::Int(4)
            } else {
                Val::Int(0)
            },
        )
        .await
    })
}

/// `email._encoded_words:decode`
fn decode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ew = locals.take("ew");
        let mut _unused = Val::None;
        let [part_1, part_2, part_3, part_4, part_5] = unpack(
            world,
            &world.call(&ew, "split", Args::new([text("?")])).await?,
        )
        .await?;
        _unused = part_1;
        let mut charset = part_2;
        let mut cte = part_3;
        let cte_string = part_4;
        _unused = part_5;
        let [part_6, part_7, part_8] = unpack(
            world,
            &world
                .call(&charset, "partition", Args::new([text("*")]))
                .await?,
        )
        .await?;
        charset = part_6;
        _unused = part_7;
        let lang = part_8;
        cte = world.call(&cte, "lower", Args::default()).await?;
        let mut bstring = world
            .call(
                &cte_string,
                "encode",
                Args::new([text("ascii"), text("surrogateescape")]),
            )
            .await?;
        let [part_9, part_10] = unpack(
            world,
            &world
                .call(
                    &item(
                        world,
                        &world.look_up("email._encoded_words:_cte_decoders").await?,
                        &cte,
                    )
                    .await?,
                    "__call__",
                    Args::new([bstring.clone()]),
                )
                .await?,
        )
        .await?;
        bstring = part_9;
        let defects = part_10;
        let mut string = Val::None;
        let mut done_11 = block(async {
            string = world
                .call(&bstring, "decode", Args::new([charset.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_12) = &done_11 {
            let error_12 = error_12.clone();
            if takes(
                world,
                &error_12,
                &world.name("builtins:UnicodeDecodeError")?,
            )
            .await?
            {
                done_11 = block(async {
                    world
                        .call(
                            &defects,
                            "append",
                            Args::new([call(
                                world,
                                "email.errors:UndecodableBytesDefect",
                                Args::new([{
                                    let mut shown_13 = String::new();
                                    shown_13.push_str(
                                        "Encoded word contains bytes not decodable using ",
                                    );
                                    shown_13 += &shown(world, &charset, 'r', "").await?;
                                    shown_13.push_str(" charset");
                                    Val::from(shown_13)
                                }]),
                            )
                            .await?]),
                        )
                        .await?;
                    string = world
                        .call(
                            &bstring,
                            "decode",
                            Args::new([charset.clone(), text("surrogateescape")]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            } else if takes(
                world,
                &error_12,
                &Val::tuple([
                    world.name("builtins:LookupError")?,
                    world.name("builtins:UnicodeEncodeError")?,
                ]),
            )
            .await?
            {
                done_11 = block(async {
                    string = world
                        .call(
                            &bstring,
                            "decode",
                            Args::new([text("ascii"), text("surrogateescape")]),
                        )
                        .await?;
                    if !equal(
                        world,
                        &world.call(&charset, "lower", Args::default()).await?,
                        &text("unknown-8bit"),
                    )
                    .await?
                    {
                        world
                            .call(
                                &defects,
                                "append",
                                Args::new([call(
                                    world,
                                    "email.errors:CharsetError",
                                    Args::new([{
                                        let mut shown_14 = String::new();
                                        shown_14.push_str("Unknown charset ");
                                        shown_14 += &shown(world, &charset, 'r', "").await?;
                                        shown_14
                                            .push_str(" in encoded word; decoded as unknown bytes");
                                        Val::from(shown_14)
                                    }]),
                                )
                                .await?]),
                            )
                            .await?;
                    }
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_11?;
        Ok(Val::tuple([
            string.clone(),
            charset.clone(),
            lang.clone(),
            defects.clone(),
        ]))
    })
}

/// `email._encoded_words:encode`
fn encode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let string = locals.take("string");
        let charset = locals.take("charset");
        let mut encoding = locals.take("encoding");
        let mut lang = locals.take("lang");
        let mut bstring = Val::None;
        if equal(world, &charset, &text("unknown-8bit")).await? {
            bstring = world
                .call(
                    &string,
                    "encode",
                    Args::new([text("utf-8"), text("surrogateescape")]),
                )
                .await?;
        } else {
            bstring = world
                .call(&string, "encode", Args::new([charset.clone()]))
                .await?;
        }
        if encoding.is_none() {
            let qlen = world
                .call(
                    &item(
                        world,
                        &world
                            .look_up("email._encoded_words:_cte_encode_length")
                            .await?,
                        &text("q"),
                    )
                    .await?,
                    "__call__",
                    Args::new([bstring.clone()]),
                )
                .await?;
            let blen = world
                .call(
                    &item(
                        world,
                        &world
                            .look_up("email._encoded_words:_cte_encode_length")
                            .await?,
                        &text("b"),
                    )
                    .await?,
                    "__call__",
                    Args::new([bstring.clone()]),
                )
                .await?;
            encoding = if ordered(
                world,
                &op(world, Op::Sub, &qlen, &blen).await?,
                &Val::Int(5),
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                text("q")
            } else {
                text("b")
            };
        }
        let encoded = world
            .call(
                &item(
                    world,
                    &world.look_up("email._encoded_words:_cte_encoders").await?,
                    &encoding,
                )
                .await?,
                "__call__",
                Args::new([bstring.clone()]),
            )
            .await?;
        if world.is_true(&lang).await? {
            lang = op(world, Op::Add, &text("*"), &lang).await?;
        }
        world
            .call(
                &text("=?{}{}?{}?{}?="),
                "format",
                Args::new([
                    charset.clone(),
                    lang.clone(),
                    encoding.clone(),
                    encoded.clone(),
                ]),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!("email._encoded_words:<lambda>:65", lambda),
    code!("email._encoded_words:decode_q", decode_q),
    code!(
        "email._encoded_words:_QByteMap.__missing__",
        qbyte_map_missing
    ),
    code!("email._encoded_words:encode_q", encode_q),
    code!("email._encoded_words:len_q", len_q),
    code!("email._encoded_words:decode_b", decode_b),
    code!("email._encoded_words:encode_b", encode_b),
    code!("email._encoded_words:len_b", len_b),
    code!("email._encoded_words:decode", decode),
    code!("email._encoded_words:encode", encode),
];
