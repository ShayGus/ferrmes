//! `email.message` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `email.message:_splitparam`
fn splitparam(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let param = locals.take("param");
        let [part_1, part_2, part_3] = unpack(
            world,
            &world
                .call(
                    &call(world, "builtins:str", Args::new([param.clone()])).await?,
                    "partition",
                    Args::new([text(";")]),
                )
                .await?,
        )
        .await?;
        let a = part_1;
        let sep = part_2;
        let b = part_3;
        if !world.is_true(&sep).await? {
            return Ok(Val::tuple([
                world.call(&a, "strip", Args::default()).await?,
                Val::None,
            ]));
        }
        Ok(Val::tuple([
            world.call(&a, "strip", Args::default()).await?,
            world.call(&b, "strip", Args::default()).await?,
        ]))
    })
}

/// `email.message:_formatparam`
fn formatparam(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut param = locals.take("param");
        let mut value = locals.take("value");
        let quote = locals.take("quote");
        if !value.is_none()
            && (ordered(
                world,
                &call(world, "builtins:len", Args::new([value.clone()])).await?,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            if world
                .is_instance(&value, &world.name("builtins:tuple")?)
                .await?
            {
                param = change(world, Op::Add, &param, &text("*")).await?;
                value = call(
                    world,
                    "email.utils:encode_rfc2231",
                    Args::new([
                        item(world, &value, &Val::Int(2)).await?,
                        item(world, &value, &Val::Int(0)).await?,
                        item(world, &value, &Val::Int(1)).await?,
                    ]),
                )
                .await?;
                return op(
                    world,
                    Op::Mod,
                    &text("%s=%s"),
                    &Val::tuple([param.clone(), value.clone()]),
                )
                .await;
            } else {
                let mut done_1 = block(async {
                    world
                        .call(&value, "encode", Args::new([text("ascii")]))
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_2) = &done_1 {
                    let error_2 = error_2.clone();
                    if takes(world, &error_2, &world.name("builtins:UnicodeEncodeError")?).await? {
                        done_1 = block(async {
                            param = change(world, Op::Add, &param, &text("*")).await?;
                            value = call(
                                world,
                                "email.utils:encode_rfc2231",
                                Args::new([value.clone(), text("utf-8"), text("")]),
                            )
                            .await?;
                            return Ok(Flow::Return(
                                op(
                                    world,
                                    Op::Mod,
                                    &text("%s=%s"),
                                    &Val::tuple([param.clone(), value.clone()]),
                                )
                                .await?,
                            ));
                        })
                        .await;
                    }
                }
                match done_1? {
                    Flow::Return(value) => return Ok(value),
                    Flow::Next | Flow::Break | Flow::Continue => {}
                }
            }
            if world.is_true(&quote).await?
                || world
                    .is_true(
                        &world
                            .call(
                                &world.look_up("email.message:tspecials").await?,
                                "search",
                                Args::new([value.clone()]),
                            )
                            .await?,
                    )
                    .await?
            {
                return op(
                    world,
                    Op::Mod,
                    &text("%s=\"%s\""),
                    &Val::tuple([
                        param.clone(),
                        call(world, "email.utils:quote", Args::new([value.clone()])).await?,
                    ]),
                )
                .await;
            } else {
                return op(
                    world,
                    Op::Mod,
                    &text("%s=%s"),
                    &Val::tuple([param.clone(), value.clone()]),
                )
                .await;
            }
        } else {
            return Ok(param.clone());
        }
    })
}

/// `email.message:_parseparam`
fn parseparam(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut s = locals.take("s");
        s = op(
            world,
            Op::Add,
            &text(";"),
            &call(world, "builtins:str", Args::new([s.clone()])).await?,
        )
        .await?;
        let plist = list(vec![]);
        let mut start = Val::Int(0);
        let mut f = Val::None;
        while equal(
            world,
            &world
                .call(&s, "find", Args::new([text(";"), start.clone()]))
                .await?,
            &start,
        )
        .await?
        {
            start = change(world, Op::Add, &start, &Val::Int(1)).await?;
            let mut end = world
                .call(&s, "find", Args::new([text(";"), start.clone()]))
                .await?;
            let [part_1, part_2] = unpack(world, &Val::tuple([start.clone(), Val::Int(0)])).await?;
            let mut ind = part_1;
            let mut diff = part_2;
            while ordered(world, &end, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                diff = change(
                    world,
                    Op::Add,
                    &diff,
                    &op(
                        world,
                        Op::Sub,
                        &world
                            .call(
                                &s,
                                "count",
                                Args::new([text("\""), ind.clone(), end.clone()]),
                            )
                            .await?,
                        &world
                            .call(
                                &s,
                                "count",
                                Args::new([text("\\\""), ind.clone(), end.clone()]),
                            )
                            .await?,
                    )
                    .await?,
                )
                .await?;
                if equal(
                    world,
                    &op(world, Op::Mod, &diff, &Val::Int(2)).await?,
                    &Val::Int(0),
                )
                .await?
                {
                    break;
                }
                let [part_3, part_4] = unpack(
                    world,
                    &Val::tuple([
                        ind.clone(),
                        world
                            .call(
                                &s,
                                "find",
                                Args::new([
                                    text(";"),
                                    op(world, Op::Add, &end, &Val::Int(1)).await?,
                                ]),
                            )
                            .await?,
                    ]),
                )
                .await?;
                end = part_3;
                ind = part_4;
            }
            if ordered(world, &end, &Val::Int(0), std::cmp::Ordering::is_lt).await? {
                end = call(world, "builtins:len", Args::new([s.clone()])).await?;
            }
            let i = world
                .call(
                    &s,
                    "find",
                    Args::new([text("="), start.clone(), end.clone()]),
                )
                .await?;
            if equal(world, &i, &Val::Int(-1)).await? {
                f = item(
                    world,
                    &s,
                    &slice(world, start.clone(), end.clone(), Val::None).await?,
                )
                .await?;
            } else {
                f = op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &world
                            .call(
                                &world
                                    .call(
                                        &item(
                                            world,
                                            &s,
                                            &slice(world, start.clone(), i.clone(), Val::None)
                                                .await?,
                                        )
                                        .await?,
                                        "rstrip",
                                        Args::default(),
                                    )
                                    .await?,
                                "lower",
                                Args::default(),
                            )
                            .await?,
                        &text("="),
                    )
                    .await?,
                    &world
                        .call(
                            &item(
                                world,
                                &s,
                                &slice(
                                    world,
                                    op(world, Op::Add, &i, &Val::Int(1)).await?,
                                    end.clone(),
                                    Val::None,
                                )
                                .await?,
                            )
                            .await?,
                            "lstrip",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
            }
            world
                .call(
                    &plist,
                    "append",
                    Args::new([world.call(&f, "strip", Args::default()).await?]),
                )
                .await?;
            start = end.clone();
        }
        Ok(plist.clone())
    })
}

/// `email.message:_unquotevalue`
fn unquotevalue(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if world
            .is_instance(&value, &world.name("builtins:tuple")?)
            .await?
        {
            return Ok(Val::tuple([
                item(world, &value, &Val::Int(0)).await?,
                item(world, &value, &Val::Int(1)).await?,
                call(
                    world,
                    "email.utils:unquote",
                    Args::new([item(world, &value, &Val::Int(2)).await?]),
                )
                .await?,
            ]));
        } else {
            return call(world, "email.utils:unquote", Args::new([value.clone()])).await;
        }
    })
}

/// `email.message:_decode_uu`
fn decode_uu(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let encoded = locals.take("encoded");
        let decoded_lines = list(vec![]);
        let encoded_lines_iter = call(
            world,
            "builtins:iter",
            Args::new([world.call(&encoded, "splitlines", Args::default()).await?]),
        )
        .await?;
        let mut line = Val::None;
        let mut mode = Val::None;
        let mut _unused = Val::None;
        let mut _path = Val::None;
        let mut each_1 = Each::of(world, &encoded_lines_iter).await?;
        let is_ended_9 = 'whole_3: {
            while let Some(thing_2) = each_1.next(world).await? {
                line = thing_2;
                if world
                    .is_true(
                        &world
                            .call(
                                &line,
                                "startswith",
                                Args::new([Val::from(vec![98, 101, 103, 105, 110, 32])]),
                            )
                            .await?,
                    )
                    .await?
                {
                    let [part_4, part_5, part_6] = unpack(
                        world,
                        &world
                            .call(
                                &world
                                    .call(
                                        &line,
                                        "removeprefix",
                                        Args::new([Val::from(vec![98, 101, 103, 105, 110, 32])]),
                                    )
                                    .await?,
                                "partition",
                                Args::new([Val::from(vec![32])]),
                            )
                            .await?,
                    )
                    .await?;
                    mode = part_4;
                    _unused = part_5;
                    _path = part_6;
                    let mut done_7 = block(async {
                        call(
                            world,
                            "builtins:int",
                            Args::new([mode.clone()]).with("base", Val::Int(8)),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_8) = &done_7 {
                        let error_8 = error_8.clone();
                        if takes(world, &error_8, &world.name("builtins:ValueError")?).await? {
                            done_7 = block(async {
                                return Ok(Flow::Continue);
                            })
                            .await;
                        }
                    } else if matches!(done_7, Ok(Flow::Next)) {
                        done_7 = block(async {
                            return Ok(Flow::Break);
                        })
                        .await;
                    }
                    match done_7? {
                        Flow::Break => break 'whole_3 false,
                        Flow::Continue => continue,
                        Flow::Next | Flow::Return(_) => {}
                    }
                }
            }
            true
        };
        if is_ended_9 {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("`begin` line not found")]),
                )
                .await?,
            )
            .await);
        }
        let mut decoded_line = Val::None;
        let mut nbytes = Val::None;
        let mut each_10 = Each::of(world, &encoded_lines_iter).await?;
        while let Some(thing_11) = each_10.next(world).await? {
            line = thing_11;
            if !world.is_true(&line).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([text("Truncated input")]),
                    )
                    .await?,
                )
                .await);
            } else if equal(
                world,
                &world
                    .call(
                        &line,
                        "strip",
                        Args::new([Val::from(vec![32, 9, 13, 10, 12])]),
                    )
                    .await?,
                &Val::from(vec![101, 110, 100]),
            )
            .await?
            {
                break;
            }
            let mut done_12 = block(async {
                decoded_line = call(world, "binascii:a2b_uu", Args::new([line.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_13) = &done_12 {
                let error_13 = error_13.clone();
                if takes(world, &error_13, &world.look_up("binascii:Error").await?).await? {
                    done_12 = block(async {
                        nbytes = op(
                            world,
                            Op::Floor,
                            &op(
                                world,
                                Op::Add,
                                &op(
                                    world,
                                    Op::Mul,
                                    &op(
                                        world,
                                        Op::And,
                                        &op(
                                            world,
                                            Op::Sub,
                                            &item(world, &line, &Val::Int(0)).await?,
                                            &Val::Int(32),
                                        )
                                        .await?,
                                        &Val::Int(63),
                                    )
                                    .await?,
                                    &Val::Int(4),
                                )
                                .await?,
                                &Val::Int(5),
                            )
                            .await?,
                            &Val::Int(3),
                        )
                        .await?;
                        decoded_line = call(
                            world,
                            "binascii:a2b_uu",
                            Args::new([item(
                                world,
                                &line,
                                &slice(world, Val::None, nbytes.clone(), Val::None).await?,
                            )
                            .await?]),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_12?;
            world
                .call(&decoded_lines, "append", Args::new([decoded_line.clone()]))
                .await?;
        }
        world
            .call(
                &Val::from(Vec::new()),
                "join",
                Args::new([decoded_lines.clone()]),
            )
            .await
    })
}

/// `email.message:Message.__init__`
fn message_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let policy = locals.take("policy");
        world.set(&this, "policy", policy.clone()).await?;
        world.set(&this, "_headers", list(vec![])).await?;
        world.set(&this, "_unixfrom", Val::None).await?;
        world.set(&this, "_payload", Val::None).await?;
        world.set(&this, "_charset", Val::None).await?;
        let value_1 = Val::None;
        world.set(&this, "preamble", value_1.clone()).await?;
        world.set(&this, "epilogue", value_1.clone()).await?;
        world.set(&this, "defects", list(vec![])).await?;
        world
            .set(&this, "_default_type", text("text/plain"))
            .await?;
        Ok(Val::None)
    })
}

/// `email.message:Message.__str__`
fn message_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.call(&this, "as_string", Args::default()).await
    })
}

/// `email.message:Message.as_string`
fn message_as_string(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let unixfrom = locals.take("unixfrom");
        let maxheaderlen = locals.take("maxheaderlen");
        let mut policy = locals.take("policy");
        let generator = world.look_up("email.generator:Generator").await?;
        policy = if policy.is_none() {
            world.get(&this, "policy").await?
        } else {
            policy.clone()
        };
        let fp = call(world, "email.message:StringIO", Args::default()).await?;
        let g = world
            .call(
                &generator,
                "__call__",
                Args::new([fp.clone()])
                    .with("mangle_from_", Val::Bool(false))
                    .with("maxheaderlen", maxheaderlen.clone())
                    .with("policy", policy.clone()),
            )
            .await?;
        world
            .call(
                &g,
                "flatten",
                Args::new([this.clone()]).with("unixfrom", unixfrom.clone()),
            )
            .await?;
        world.call(&fp, "getvalue", Args::default()).await
    })
}

/// `email.message:Message.__bytes__`
fn message_bytes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.call(&this, "as_bytes", Args::default()).await
    })
}

/// `email.message:Message.as_bytes`
fn message_as_bytes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let unixfrom = locals.take("unixfrom");
        let mut policy = locals.take("policy");
        let bytesgenerator = world.look_up("email.generator:BytesGenerator").await?;
        policy = if policy.is_none() {
            world.get(&this, "policy").await?
        } else {
            policy.clone()
        };
        let fp = call(world, "email.message:BytesIO", Args::default()).await?;
        let g = world
            .call(
                &bytesgenerator,
                "__call__",
                Args::new([fp.clone()])
                    .with("mangle_from_", Val::Bool(false))
                    .with("policy", policy.clone()),
            )
            .await?;
        world
            .call(
                &g,
                "flatten",
                Args::new([this.clone()]).with("unixfrom", unixfrom.clone()),
            )
            .await?;
        world.call(&fp, "getvalue", Args::default()).await
    })
}

/// `email.message:Message.is_multipart`
fn message_is_multipart(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(Val::Bool(
            world
                .is_instance(
                    &world.get(&this, "_payload").await?,
                    &world.name("builtins:list")?,
                )
                .await?,
        ))
    })
}

/// `email.message:Message.set_unixfrom`
fn message_set_unixfrom(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let unixfrom = locals.take("unixfrom");
        world.set(&this, "_unixfrom", unixfrom.clone()).await?;
        Ok(Val::None)
    })
}

/// `email.message:Message.get_unixfrom`
fn message_get_unixfrom(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.get(&this, "_unixfrom").await
    })
}

/// `email.message:Message.attach`
fn message_attach(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let payload = locals.take("payload");
        if world.get(&this, "_payload").await?.is_none() {
            world
                .set(&this, "_payload", list(vec![payload.clone()]))
                .await?;
        } else {
            let mut done_1 = block(async {
                world
                    .call(
                        &world.get(&this, "_payload").await?,
                        "append",
                        Args::new([payload.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                    done_1 = block(async {
                        return Err(raised(
                            world,
                            &call(
                                world,
                                "builtins:TypeError",
                                Args::new([text(
                                    "Attach is not valid on a message with a non-multipart payload",
                                )]),
                            )
                            .await?,
                        )
                        .await);
                    })
                    .await;
                }
            }
            done_1?;
        }
        Ok(Val::None)
    })
}

/// `email.message:Message.get_payload`
fn message_get_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let i = locals.take("i");
        let decode = locals.take("decode");
        if world
            .is_true(&world.call(&this, "is_multipart", Args::default()).await?)
            .await?
        {
            if world.is_true(&decode).await? {
                return Ok(Val::None);
            }
            if i.is_none() {
                return world.get(&this, "_payload").await;
            } else {
                return item(world, &world.get(&this, "_payload").await?, &i).await;
            }
        }
        if !i.is_none()
            && !(world
                .is_instance(
                    &world.get(&this, "_payload").await?,
                    &world.name("builtins:list")?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:TypeError",
                    Args::new([op(
                        world,
                        Op::Mod,
                        &text("Expected list, got %s"),
                        &call(
                            world,
                            "builtins:type",
                            Args::new([world.get(&this, "_payload").await?]),
                        )
                        .await?,
                    )
                    .await?]),
                )
                .await?,
            )
            .await);
        }
        let mut payload = world.get(&this, "_payload").await?;
        let mut cte = world
            .call(
                &this,
                "get",
                Args::new([text("content-transfer-encoding"), text("")]),
            )
            .await?;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([cte.clone(), text("cte")]),
                )
                .await?,
            )
            .await?
        {
            cte = world.get(&cte, "cte").await?;
        } else {
            cte = world
                .call(
                    &world
                        .call(
                            &call(world, "builtins:str", Args::new([cte.clone()])).await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    "lower",
                    Args::default(),
                )
                .await?;
        }
        let mut bpayload = Val::None;
        if !world.is_true(&decode).await? {
            if world
                .is_instance(&payload, &world.name("builtins:str")?)
                .await?
                && world
                    .is_true(
                        &call(
                            world,
                            "email.utils:_has_surrogates",
                            Args::new([payload.clone()]),
                        )
                        .await?,
                    )
                    .await?
            {
                let mut done_1 = block(async {
                    bpayload = world
                        .call(
                            &payload,
                            "encode",
                            Args::new([text("ascii"), text("surrogateescape")]),
                        )
                        .await?;
                    let mut done_2 = block(async {
                        payload = world
                            .call(
                                &bpayload,
                                "decode",
                                Args::new([
                                    world
                                        .call(
                                            &this,
                                            "get_content_charset",
                                            Args::new([text("ascii")]),
                                        )
                                        .await?,
                                    text("replace"),
                                ]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_3) = &done_2 {
                        let error_3 = error_3.clone();
                        if takes(world, &error_3, &world.name("builtins:LookupError")?).await? {
                            done_2 = block(async {
                                payload = world
                                    .call(
                                        &bpayload,
                                        "decode",
                                        Args::new([text("ascii"), text("replace")]),
                                    )
                                    .await?;
                                Ok(Flow::Next)
                            })
                            .await;
                        }
                    }
                    done_2?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_4) = &done_1 {
                    let error_4 = error_4.clone();
                    if takes(world, &error_4, &world.name("builtins:UnicodeEncodeError")?).await? {
                        done_1 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                done_1?;
            }
            return Ok(payload.clone());
        }
        if world
            .is_instance(&payload, &world.name("builtins:str")?)
            .await?
        {
            let mut done_5 = block(async {
                bpayload = world
                    .call(
                        &payload,
                        "encode",
                        Args::new([text("ascii"), text("surrogateescape")]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:UnicodeEncodeError")?).await? {
                    done_5 = block(async {
                        bpayload = world
                            .call(&payload, "encode", Args::new([text("raw-unicode-escape")]))
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_5?;
        } else {
            bpayload = payload.clone();
        }
        if equal(world, &cte, &text("quoted-printable")).await? {
            return call(world, "quopri:decodestring", Args::new([bpayload.clone()])).await;
        } else if equal(world, &cte, &text("base64")).await? {
            let [part_7, part_8] = unpack(
                world,
                &call(
                    world,
                    "email.message:decode_b",
                    Args::new([world
                        .call(
                            &Val::from(Vec::new()),
                            "join",
                            Args::new([world
                                .call(&bpayload, "splitlines", Args::default())
                                .await?]),
                        )
                        .await?]),
                )
                .await?,
            )
            .await?;
            let value = part_7;
            let defects = part_8;
            let mut each_9 = Each::of(world, &defects).await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let defect = thing_10;
                world
                    .call(
                        &world.get(&this, "policy").await?,
                        "handle_defect",
                        Args::new([this.clone(), defect.clone()]),
                    )
                    .await?;
            }
            return Ok(value.clone());
        } else if contains(
            world,
            &Val::tuple([
                text("x-uuencode"),
                text("uuencode"),
                text("uue"),
                text("x-uue"),
            ]),
            &cte,
        )
        .await?
        {
            let mut done_11 = block(async {
                return Ok(Flow::Return(
                    call(
                        world,
                        "email.message:_decode_uu",
                        Args::new([bpayload.clone()]),
                    )
                    .await?,
                ));
            })
            .await;
            if let Err(error_12) = &done_11 {
                let error_12 = error_12.clone();
                if takes(world, &error_12, &world.name("builtins:ValueError")?).await? {
                    done_11 = block(async {
                        return Ok(Flow::Return(bpayload.clone()));
                    })
                    .await;
                }
            }
            match done_11? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        if world
            .is_instance(&payload, &world.name("builtins:str")?)
            .await?
        {
            return Ok(bpayload.clone());
        }
        Ok(payload.clone())
    })
}

/// `email.message:Message.set_payload`
fn message_set_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut payload = locals.take("payload");
        let mut charset = locals.take("charset");
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([payload.clone(), text("encode")]),
                )
                .await?,
            )
            .await?
        {
            if charset.is_none() {
                world.set(&this, "_payload", payload.clone()).await?;
                return Ok(Val::None);
            }
            if !(world
                .is_instance(&charset, &world.look_up("email.message:Charset").await?)
                .await?)
            {
                charset =
                    call(world, "email.message:Charset", Args::new([charset.clone()])).await?;
            }
            payload = world
                .call(
                    &payload,
                    "encode",
                    Args::new([
                        world.get(&charset, "output_charset").await?,
                        text("surrogateescape"),
                    ]),
                )
                .await?;
        }
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([payload.clone(), text("decode")]),
                )
                .await?,
            )
            .await?
        {
            world
                .set(
                    &this,
                    "_payload",
                    world
                        .call(
                            &payload,
                            "decode",
                            Args::new([text("ascii"), text("surrogateescape")]),
                        )
                        .await?,
                )
                .await?;
        } else {
            world.set(&this, "_payload", payload.clone()).await?;
        }
        if !charset.is_none() {
            world
                .call(&this, "set_charset", Args::new([charset.clone()]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `email.message:Message.set_charset`
fn message_set_charset(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut charset = locals.take("charset");
        if charset.is_none() {
            world
                .call(&this, "del_param", Args::new([text("charset")]))
                .await?;
            world.set(&this, "_charset", Val::None).await?;
            return Ok(Val::None);
        }
        if !(world
            .is_instance(&charset, &world.look_up("email.message:Charset").await?)
            .await?)
        {
            charset = call(world, "email.message:Charset", Args::new([charset.clone()])).await?;
        }
        world.set(&this, "_charset", charset.clone()).await?;
        if !contains(world, &this, &text("MIME-Version")).await? {
            world
                .call(
                    &this,
                    "add_header",
                    Args::new([text("MIME-Version"), text("1.0")]),
                )
                .await?;
        }
        if !contains(world, &this, &text("Content-Type")).await? {
            world
                .call(
                    &this,
                    "add_header",
                    Args::new([text("Content-Type"), text("text/plain")]).with(
                        "charset",
                        world
                            .call(&charset, "get_output_charset", Args::default())
                            .await?,
                    ),
                )
                .await?;
        } else {
            world
                .call(
                    &this,
                    "set_param",
                    Args::new([
                        text("charset"),
                        world
                            .call(&charset, "get_output_charset", Args::default())
                            .await?,
                    ]),
                )
                .await?;
        }
        if !equal(
            world,
            &charset,
            &world
                .call(&charset, "get_output_charset", Args::default())
                .await?,
        )
        .await?
        {
            world
                .set(
                    &this,
                    "_payload",
                    world
                        .call(
                            &charset,
                            "body_encode",
                            Args::new([world.get(&this, "_payload").await?]),
                        )
                        .await?,
                )
                .await?;
        }
        if !contains(world, &this, &text("Content-Transfer-Encoding")).await? {
            let cte = world
                .call(&charset, "get_body_encoding", Args::default())
                .await?;
            let mut done_1 = block(async {
                world
                    .call(&cte, "__call__", Args::new([this.clone()]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:TypeError")?).await? {
                    done_1 = block(async {
                        let mut payload = world.get(&this, "_payload").await?;
                        if world.is_true(&payload).await? {
                            let mut done_3 = block(async {
                                payload = world
                                    .call(
                                        &payload,
                                        "encode",
                                        Args::new([text("ascii"), text("surrogateescape")]),
                                    )
                                    .await?;
                                Ok(Flow::Next)
                            })
                            .await;
                            if let Err(error_4) = &done_3 {
                                let error_4 = error_4.clone();
                                if takes(world, &error_4, &world.name("builtins:UnicodeError")?)
                                    .await?
                                {
                                    done_3 = block(async {
                                        payload = world
                                            .call(
                                                &payload,
                                                "encode",
                                                Args::new([world
                                                    .get(&charset, "output_charset")
                                                    .await?]),
                                            )
                                            .await?;
                                        Ok(Flow::Next)
                                    })
                                    .await;
                                }
                            }
                            done_3?;
                        }
                        world
                            .set(
                                &this,
                                "_payload",
                                world
                                    .call(&charset, "body_encode", Args::new([payload.clone()]))
                                    .await?,
                            )
                            .await?;
                        world
                            .call(
                                &this,
                                "add_header",
                                Args::new([text("Content-Transfer-Encoding"), cte.clone()]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_1?;
        }
        Ok(Val::None)
    })
}

/// `email.message:Message.get_charset`
fn message_get_charset(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.get(&this, "_charset").await
    })
}

/// `email.message:Message.__len__`
fn message_len(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:len",
            Args::new([world.get(&this, "_headers").await?]),
        )
        .await
    })
}

/// `email.message:Message.__getitem__`
fn message_getitem(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        world.call(&this, "get", Args::new([name.clone()])).await
    })
}

/// `email.message:Message.__setitem__`
fn message_setitem(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let val = locals.take("val");
        let max_count = world
            .call(
                &world.get(&this, "policy").await?,
                "header_max_count",
                Args::new([name.clone()]),
            )
            .await?;
        if world.is_true(&max_count).await? {
            let lname = world.call(&name, "lower", Args::default()).await?;
            let mut found = Val::Int(0);
            let mut each_1 = Each::of(world, &world.get(&this, "_headers").await?).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let [part_3, part_4] = unpack(world, &thing_2).await?;
                let k = part_3;
                let _v = part_4;
                if equal(
                    world,
                    &world.call(&k, "lower", Args::default()).await?,
                    &lname,
                )
                .await?
                {
                    found = change(world, Op::Add, &found, &Val::Int(1)).await?;
                    if ordered(world, &found, &max_count, std::cmp::Ordering::is_ge).await? {
                        return Err(raised(
                            world,
                            &call(
                                world,
                                "builtins:ValueError",
                                Args::new([world
                                    .call(
                                        &text("There may be at most {} {} headers in a message"),
                                        "format",
                                        Args::new([max_count.clone(), name.clone()]),
                                    )
                                    .await?]),
                            )
                            .await?,
                        )
                        .await);
                    }
                }
            }
        }
        world
            .call(
                &world.get(&this, "_headers").await?,
                "append",
                Args::new([world
                    .call(
                        &world.get(&this, "policy").await?,
                        "header_store_parse",
                        Args::new([name.clone(), val.clone()]),
                    )
                    .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `email.message:Message.__delitem__`
fn message_delitem(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut name = locals.take("name");
        name = world.call(&name, "lower", Args::default()).await?;
        let newheaders = list(vec![]);
        let mut each_1 = Each::of(world, &world.get(&this, "_headers").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let k = part_3;
            let v = part_4;
            if !equal(
                world,
                &world.call(&k, "lower", Args::default()).await?,
                &name,
            )
            .await?
            {
                world
                    .call(
                        &newheaders,
                        "append",
                        Args::new([Val::tuple([k.clone(), v.clone()])]),
                    )
                    .await?;
            }
        }
        world.set(&this, "_headers", newheaders.clone()).await?;
        Ok(Val::None)
    })
}

/// `email.message:Message.__contains__`
fn message_contains(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let name_lower = world.call(&name, "lower", Args::default()).await?;
        let mut each_1 = Each::of(world, &world.get(&this, "_headers").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let k = part_3;
            let _v = part_4;
            if equal(
                world,
                &name_lower,
                &world.call(&k, "lower", Args::default()).await?,
            )
            .await?
            {
                return Ok(Val::Bool(true));
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `email.message:Message.__iter__`
fn message_iter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut each_1 = Each::of(world, &world.get(&this, "_headers").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let field = part_3;
            let _value = part_4;
            locals.give(field.clone()).await?;
        }
        Ok(Val::None)
    })
}

/// `email.message:Message.keys`
fn message_keys(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &world.get(&this, "_headers").await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let k = part_4;
                let _v = part_5;
                all_1.push(k.clone());
            }
            all_1
        }))
    })
}

/// `email.message:Message.values`
fn message_values(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &world.get(&this, "_headers").await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let k = part_4;
                let v = part_5;
                all_1.push(
                    world
                        .call(
                            &world.get(&this, "policy").await?,
                            "header_fetch_parse",
                            Args::new([k.clone(), v.clone()]),
                        )
                        .await?,
                );
            }
            all_1
        }))
    })
}

/// `email.message:Message.items`
fn message_items(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &world.get(&this, "_headers").await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let k = part_4;
                let v = part_5;
                all_1.push(Val::tuple([
                    k.clone(),
                    world
                        .call(
                            &world.get(&this, "policy").await?,
                            "header_fetch_parse",
                            Args::new([k.clone(), v.clone()]),
                        )
                        .await?,
                ]));
            }
            all_1
        }))
    })
}

/// `email.message:Message.get`
fn message_get(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut name = locals.take("name");
        let failobj = locals.take("failobj");
        name = world.call(&name, "lower", Args::default()).await?;
        let mut each_1 = Each::of(world, &world.get(&this, "_headers").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let k = part_3;
            let v = part_4;
            if equal(
                world,
                &world.call(&k, "lower", Args::default()).await?,
                &name,
            )
            .await?
            {
                return world
                    .call(
                        &world.get(&this, "policy").await?,
                        "header_fetch_parse",
                        Args::new([k.clone(), v.clone()]),
                    )
                    .await;
            }
        }
        Ok(failobj.clone())
    })
}

/// `email.message:Message.set_raw`
fn message_set_raw(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let value = locals.take("value");
        world
            .call(
                &world.get(&this, "_headers").await?,
                "append",
                Args::new([Val::tuple([name.clone(), value.clone()])]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `email.message:Message.raw_items`
fn message_raw_items(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:iter",
            Args::new([world
                .call(
                    &world.get(&this, "_headers").await?,
                    "copy",
                    Args::default(),
                )
                .await?]),
        )
        .await
    })
}

/// `email.message:Message.get_all`
fn message_get_all(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut name = locals.take("name");
        let failobj = locals.take("failobj");
        let values = list(vec![]);
        name = world.call(&name, "lower", Args::default()).await?;
        let mut each_1 = Each::of(world, &world.get(&this, "_headers").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let k = part_3;
            let v = part_4;
            if equal(
                world,
                &world.call(&k, "lower", Args::default()).await?,
                &name,
            )
            .await?
            {
                world
                    .call(
                        &values,
                        "append",
                        Args::new([world
                            .call(
                                &world.get(&this, "policy").await?,
                                "header_fetch_parse",
                                Args::new([k.clone(), v.clone()]),
                            )
                            .await?]),
                    )
                    .await?;
            }
        }
        if !world.is_true(&values).await? {
            return Ok(failobj.clone());
        }
        Ok(values.clone())
    })
}

/// `email.message:Message.add_header`
fn message_add_header(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("_name");
        let value = locals.take("_value");
        let params = locals.take("_params");
        let parts = list(vec![]);
        let mut each_1 =
            Each::of(world, &world.call(&params, "items", Args::default()).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let k = part_3;
            let v = part_4;
            if v.is_none() {
                world
                    .call(
                        &parts,
                        "append",
                        Args::new([world
                            .call(&k, "replace", Args::new([text("_"), text("-")]))
                            .await?]),
                    )
                    .await?;
            } else {
                world
                    .call(
                        &parts,
                        "append",
                        Args::new([call(
                            world,
                            "email.message:_formatparam",
                            Args::new([
                                world
                                    .call(&k, "replace", Args::new([text("_"), text("-")]))
                                    .await?,
                                v.clone(),
                            ]),
                        )
                        .await?]),
                    )
                    .await?;
            }
        }
        if !value.is_none() {
            world
                .call(&parts, "insert", Args::new([Val::Int(0), value.clone()]))
                .await?;
        }
        put_item(
            world,
            &this,
            &name,
            world
                .call(
                    &world.look_up("email.message:SEMISPACE").await?,
                    "join",
                    Args::new([parts.clone()]),
                )
                .await?,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `email.message:Message.replace_header`
fn message_replace_header(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut name = locals.take("_name");
        let value = locals.take("_value");
        name = world.call(&name, "lower", Args::default()).await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:zip",
                Args::new([
                    call(
                        world,
                        "builtins:range",
                        Args::new([call(
                            world,
                            "builtins:len",
                            Args::new([world.get(&this, "_headers").await?]),
                        )
                        .await?]),
                    )
                    .await?,
                    world.get(&this, "_headers").await?,
                ]),
            )
            .await?,
        )
        .await?;
        let is_ended_9 = 'whole_7: {
            while let Some(thing_2) = each_1.next(world).await? {
                let [part_3, part_4] = unpack(world, &thing_2).await?;
                let i = part_3;
                let [part_5, part_6] = unpack(world, &part_4).await?;
                let k = part_5;
                let _v = part_6;
                if equal(
                    world,
                    &world.call(&k, "lower", Args::default()).await?,
                    &name,
                )
                .await?
                {
                    let new_8 = world
                        .call(
                            &world.get(&this, "policy").await?,
                            "header_store_parse",
                            Args::new([k.clone(), value.clone()]),
                        )
                        .await?;
                    put_item(world, &world.get(&this, "_headers").await?, &i, new_8).await?;
                    break 'whole_7 false;
                }
            }
            true
        };
        if is_ended_9 {
            return Err(raised(
                world,
                &call(world, "builtins:KeyError", Args::new([name.clone()])).await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `email.message:Message.get_content_type`
fn message_get_content_type(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let missing = call(world, "builtins:object", Args::default()).await?;
        let value = world
            .call(
                &this,
                "get",
                Args::new([text("content-type"), missing.clone()]),
            )
            .await?;
        if is_same(&value, &missing) {
            return world.call(&this, "get_default_type", Args::default()).await;
        }
        let ctype = world
            .call(
                &item(
                    world,
                    &call(
                        world,
                        "email.message:_splitparam",
                        Args::new([value.clone()]),
                    )
                    .await?,
                    &Val::Int(0),
                )
                .await?,
                "lower",
                Args::default(),
            )
            .await?;
        if !equal(
            world,
            &world.call(&ctype, "count", Args::new([text("/")])).await?,
            &Val::Int(1),
        )
        .await?
        {
            return Ok(text("text/plain"));
        }
        Ok(ctype.clone())
    })
}

/// `email.message:Message.get_content_maintype`
fn message_get_content_maintype(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let ctype = world
            .call(&this, "get_content_type", Args::default())
            .await?;
        item(
            world,
            &world.call(&ctype, "split", Args::new([text("/")])).await?,
            &Val::Int(0),
        )
        .await
    })
}

/// `email.message:Message.get_content_subtype`
fn message_get_content_subtype(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let ctype = world
            .call(&this, "get_content_type", Args::default())
            .await?;
        item(
            world,
            &world.call(&ctype, "split", Args::new([text("/")])).await?,
            &Val::Int(1),
        )
        .await
    })
}

/// `email.message:Message.get_default_type`
fn message_get_default_type(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.get(&this, "_default_type").await
    })
}

/// `email.message:Message.set_default_type`
fn message_set_default_type(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let ctype = locals.take("ctype");
        world.set(&this, "_default_type", ctype.clone()).await?;
        Ok(Val::None)
    })
}

/// `email.message:Message._get_params_preserve`
fn message_get_params_preserve(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let failobj = locals.take("failobj");
        let header = locals.take("header");
        let missing = call(world, "builtins:object", Args::default()).await?;
        let value = world
            .call(&this, "get", Args::new([header.clone(), missing.clone()]))
            .await?;
        if is_same(&value, &missing) {
            return Ok(failobj.clone());
        }
        let mut params = list(vec![]);
        let mut name = Val::None;
        let mut val = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "email.message:_parseparam",
                Args::new([value.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let p = thing_2;
            let mut done_3 = block(async {
                let [part_4, part_5] = unpack(
                    world,
                    &world
                        .call(&p, "split", Args::new([text("="), Val::Int(1)]))
                        .await?,
                )
                .await?;
                name = part_4;
                val = part_5;
                name = world.call(&name, "strip", Args::default()).await?;
                val = world.call(&val, "strip", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_3 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:ValueError")?).await? {
                    done_3 = block(async {
                        name = world.call(&p, "strip", Args::default()).await?;
                        val = text("");
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_3?;
            world
                .call(
                    &params,
                    "append",
                    Args::new([Val::tuple([name.clone(), val.clone()])]),
                )
                .await?;
        }
        params = call(
            world,
            "email.utils:decode_params",
            Args::new([params.clone()]),
        )
        .await?;
        Ok(params.clone())
    })
}

/// `email.message:Message.get_params`
fn message_get_params(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let failobj = locals.take("failobj");
        let header = locals.take("header");
        let unquote = locals.take("unquote");
        let missing = call(world, "builtins:object", Args::default()).await?;
        let params = world
            .call(
                &this,
                "_get_params_preserve",
                Args::new([missing.clone(), header.clone()]),
            )
            .await?;
        if is_same(&params, &missing) {
            return Ok(failobj.clone());
        }
        if world.is_true(&unquote).await? {
            return Ok(list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &params).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let k = part_4;
                    let v = part_5;
                    all_1.push(Val::tuple([
                        k.clone(),
                        call(world, "email.message:_unquotevalue", Args::new([v.clone()])).await?,
                    ]));
                }
                all_1
            }));
        } else {
            return Ok(params.clone());
        }
    })
}

/// `email.message:Message.get_param`
fn message_get_param(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let param = locals.take("param");
        let failobj = locals.take("failobj");
        let header = locals.take("header");
        let unquote = locals.take("unquote");
        if !contains(world, &this, &header).await? {
            return Ok(failobj.clone());
        }
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &this,
                    "_get_params_preserve",
                    Args::new([failobj.clone(), header.clone()]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let k = part_3;
            let v = part_4;
            if equal(
                world,
                &world.call(&k, "lower", Args::default()).await?,
                &world.call(&param, "lower", Args::default()).await?,
            )
            .await?
            {
                if world.is_true(&unquote).await? {
                    return call(world, "email.message:_unquotevalue", Args::new([v.clone()]))
                        .await;
                } else {
                    return Ok(v.clone());
                }
            }
        }
        Ok(failobj.clone())
    })
}

/// `email.message:Message.set_param`
fn message_set_param(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let param = locals.take("param");
        let mut value = locals.take("value");
        let header = locals.take("header");
        let requote = locals.take("requote");
        let charset = locals.take("charset");
        let language = locals.take("language");
        let replace = locals.take("replace");
        if !(world
            .is_instance(&value, &world.name("builtins:tuple")?)
            .await?)
            && world.is_true(&charset).await?
        {
            value = Val::tuple([charset.clone(), language.clone(), value.clone()]);
        }
        let mut ctype = Val::None;
        if (!contains(world, &this, &header).await?)
            && (equal(
                world,
                &world.call(&header, "lower", Args::default()).await?,
                &text("content-type"),
            )
            .await?)
        {
            ctype = text("text/plain");
        } else {
            ctype = world
                .call(&this, "get", Args::new([header.clone()]))
                .await?;
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &this,
                        "get_param",
                        Args::new([param.clone()]).with("header", header.clone()),
                    )
                    .await?,
            )
            .await?)
        {
            if !world.is_true(&ctype).await? {
                ctype = call(
                    world,
                    "email.message:_formatparam",
                    Args::new([param.clone(), value.clone(), requote.clone()]),
                )
                .await?;
            } else {
                ctype = world
                    .call(
                        &world.look_up("email.message:SEMISPACE").await?,
                        "join",
                        Args::new([list(vec![
                            ctype.clone(),
                            call(
                                world,
                                "email.message:_formatparam",
                                Args::new([param.clone(), value.clone(), requote.clone()]),
                            )
                            .await?,
                        ])]),
                    )
                    .await?;
            }
        } else {
            ctype = text("");
            let mut each_1 = Each::of(
                world,
                &world
                    .call(
                        &this,
                        "get_params",
                        Args::default()
                            .with("header", header.clone())
                            .with("unquote", requote.clone()),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let [part_3, part_4] = unpack(world, &thing_2).await?;
                let old_param = part_3;
                let old_value = part_4;
                let mut append_param = text("");
                if equal(
                    world,
                    &world.call(&old_param, "lower", Args::default()).await?,
                    &world.call(&param, "lower", Args::default()).await?,
                )
                .await?
                {
                    append_param = call(
                        world,
                        "email.message:_formatparam",
                        Args::new([param.clone(), value.clone(), requote.clone()]),
                    )
                    .await?;
                } else {
                    append_param = call(
                        world,
                        "email.message:_formatparam",
                        Args::new([old_param.clone(), old_value.clone(), requote.clone()]),
                    )
                    .await?;
                }
                if !world.is_true(&ctype).await? {
                    ctype = append_param.clone();
                } else {
                    ctype = world
                        .call(
                            &world.look_up("email.message:SEMISPACE").await?,
                            "join",
                            Args::new([list(vec![ctype.clone(), append_param.clone()])]),
                        )
                        .await?;
                }
            }
        }
        if !equal(
            world,
            &ctype,
            &world
                .call(&this, "get", Args::new([header.clone()]))
                .await?,
        )
        .await?
        {
            if world.is_true(&replace).await? {
                world
                    .call(
                        &this,
                        "replace_header",
                        Args::new([header.clone(), ctype.clone()]),
                    )
                    .await?;
            } else {
                remove_item(world, &this, &header).await?;
                put_item(world, &this, &header, ctype.clone()).await?;
            }
        }
        Ok(Val::None)
    })
}

/// `email.message:Message.del_param`
fn message_del_param(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let param = locals.take("param");
        let header = locals.take("header");
        let requote = locals.take("requote");
        if !contains(world, &this, &header).await? {
            return Ok(Val::None);
        }
        let mut new_ctype = text("");
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &this,
                    "get_params",
                    Args::default()
                        .with("header", header.clone())
                        .with("unquote", requote.clone()),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let p = part_3;
            let v = part_4;
            if !equal(
                world,
                &world.call(&p, "lower", Args::default()).await?,
                &world.call(&param, "lower", Args::default()).await?,
            )
            .await?
            {
                if !world.is_true(&new_ctype).await? {
                    new_ctype = call(
                        world,
                        "email.message:_formatparam",
                        Args::new([p.clone(), v.clone(), requote.clone()]),
                    )
                    .await?;
                } else {
                    new_ctype = world
                        .call(
                            &world.look_up("email.message:SEMISPACE").await?,
                            "join",
                            Args::new([list(vec![
                                new_ctype.clone(),
                                call(
                                    world,
                                    "email.message:_formatparam",
                                    Args::new([p.clone(), v.clone(), requote.clone()]),
                                )
                                .await?,
                            ])]),
                        )
                        .await?;
                }
            }
        }
        if !equal(
            world,
            &new_ctype,
            &world
                .call(&this, "get", Args::new([header.clone()]))
                .await?,
        )
        .await?
        {
            remove_item(world, &this, &header).await?;
            put_item(world, &this, &header, new_ctype.clone()).await?;
        }
        Ok(Val::None)
    })
}

/// `email.message:Message.set_type`
fn message_set_type(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let type_ = locals.take("type");
        let header = locals.take("header");
        let requote = locals.take("requote");
        if !(equal(
            world,
            &world.call(&type_, "count", Args::new([text("/")])).await?,
            &Val::Int(1),
        )
        .await?)
        {
            return Err(raised(world, &world.name("builtins:ValueError")?).await);
        }
        if equal(
            world,
            &world.call(&header, "lower", Args::default()).await?,
            &text("content-type"),
        )
        .await?
        {
            remove_item(world, &this, &text("mime-version")).await?;
            put_item(world, &this, &text("MIME-Version"), text("1.0")).await?;
        }
        if !contains(world, &this, &header).await? {
            put_item(world, &this, &header, type_.clone()).await?;
            return Ok(Val::None);
        }
        let params = world
            .call(
                &this,
                "get_params",
                Args::default()
                    .with("header", header.clone())
                    .with("unquote", requote.clone()),
            )
            .await?;
        remove_item(world, &this, &header).await?;
        put_item(world, &this, &header, type_.clone()).await?;
        let mut each_1 = Each::of(
            world,
            &item(
                world,
                &params,
                &slice(world, Val::Int(1), Val::None, Val::None).await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let p = part_3;
            let v = part_4;
            world
                .call(
                    &this,
                    "set_param",
                    Args::new([p.clone(), v.clone(), header.clone(), requote.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `email.message:Message.get_filename`
fn message_get_filename(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let failobj = locals.take("failobj");
        let missing = call(world, "builtins:object", Args::default()).await?;
        let mut filename = world
            .call(
                &this,
                "get_param",
                Args::new([
                    text("filename"),
                    missing.clone(),
                    text("content-disposition"),
                ]),
            )
            .await?;
        if is_same(&filename, &missing) {
            filename = world
                .call(
                    &this,
                    "get_param",
                    Args::new([text("name"), missing.clone(), text("content-type")]),
                )
                .await?;
        }
        if is_same(&filename, &missing) {
            return Ok(failobj.clone());
        }
        world
            .call(
                &call(
                    world,
                    "email.utils:collapse_rfc2231_value",
                    Args::new([filename.clone()]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await
    })
}

/// `email.message:Message.get_boundary`
fn message_get_boundary(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let failobj = locals.take("failobj");
        let missing = call(world, "builtins:object", Args::default()).await?;
        let boundary = world
            .call(
                &this,
                "get_param",
                Args::new([text("boundary"), missing.clone()]),
            )
            .await?;
        if is_same(&boundary, &missing) {
            return Ok(failobj.clone());
        }
        world
            .call(
                &call(
                    world,
                    "email.utils:collapse_rfc2231_value",
                    Args::new([boundary.clone()]),
                )
                .await?,
                "rstrip",
                Args::default(),
            )
            .await
    })
}

/// `email.message:Message.set_boundary`
fn message_set_boundary(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let boundary = locals.take("boundary");
        let missing = call(world, "builtins:object", Args::default()).await?;
        let params = world
            .call(
                &this,
                "_get_params_preserve",
                Args::new([missing.clone(), text("content-type")]),
            )
            .await?;
        if is_same(&params, &missing) {
            return Err(raised(
                world,
                &call(
                    world,
                    "email.errors:HeaderParseError",
                    Args::new([text("No Content-Type header found")]),
                )
                .await?,
            )
            .await);
        }
        let newparams = list(vec![]);
        let mut foundp = Val::Bool(false);
        let mut each_1 = Each::of(world, &params).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let pk = part_3;
            let pv = part_4;
            if equal(
                world,
                &world.call(&pk, "lower", Args::default()).await?,
                &text("boundary"),
            )
            .await?
            {
                world
                    .call(
                        &newparams,
                        "append",
                        Args::new([Val::tuple([
                            text("boundary"),
                            op(world, Op::Mod, &text("\"%s\""), &boundary).await?,
                        ])]),
                    )
                    .await?;
                foundp = Val::Bool(true);
            } else {
                world
                    .call(
                        &newparams,
                        "append",
                        Args::new([Val::tuple([pk.clone(), pv.clone()])]),
                    )
                    .await?;
            }
        }
        if !world.is_true(&foundp).await? {
            world
                .call(
                    &newparams,
                    "append",
                    Args::new([Val::tuple([
                        text("boundary"),
                        op(world, Op::Mod, &text("\"%s\""), &boundary).await?,
                    ])]),
                )
                .await?;
        }
        let newheaders = list(vec![]);
        let mut parts = Val::None;
        let mut k = Val::None;
        let mut val = Val::None;
        let mut each_5 = Each::of(world, &world.get(&this, "_headers").await?).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let [part_7, part_8] = unpack(world, &thing_6).await?;
            let h = part_7;
            let mut v = part_8;
            if equal(
                world,
                &world.call(&h, "lower", Args::default()).await?,
                &text("content-type"),
            )
            .await?
            {
                parts = list(vec![]);
                let mut each_9 = Each::of(world, &newparams).await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    let [part_11, part_12] = unpack(world, &thing_10).await?;
                    k = part_11;
                    v = part_12;
                    if equal(world, &v, &text("")).await? {
                        world.call(&parts, "append", Args::new([k.clone()])).await?;
                    } else {
                        world
                            .call(
                                &parts,
                                "append",
                                Args::new([op(
                                    world,
                                    Op::Mod,
                                    &text("%s=%s"),
                                    &Val::tuple([k.clone(), v.clone()]),
                                )
                                .await?]),
                            )
                            .await?;
                    }
                }
                val = world
                    .call(
                        &world.look_up("email.message:SEMISPACE").await?,
                        "join",
                        Args::new([parts.clone()]),
                    )
                    .await?;
                world
                    .call(
                        &newheaders,
                        "append",
                        Args::new([world
                            .call(
                                &world.get(&this, "policy").await?,
                                "header_store_parse",
                                Args::new([h.clone(), val.clone()]),
                            )
                            .await?]),
                    )
                    .await?;
            } else {
                world
                    .call(
                        &newheaders,
                        "append",
                        Args::new([Val::tuple([h.clone(), v.clone()])]),
                    )
                    .await?;
            }
        }
        world.set(&this, "_headers", newheaders.clone()).await?;
        Ok(Val::None)
    })
}

/// `email.message:Message.get_content_charset`
fn message_get_content_charset(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let failobj = locals.take("failobj");
        let missing = call(world, "builtins:object", Args::default()).await?;
        let mut charset = world
            .call(
                &this,
                "get_param",
                Args::new([text("charset"), missing.clone()]),
            )
            .await?;
        if is_same(&charset, &missing) {
            return Ok(failobj.clone());
        }
        if world
            .is_instance(&charset, &world.name("builtins:tuple")?)
            .await?
        {
            let pcharset = {
                let first_1 = item(world, &charset, &Val::Int(0)).await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("us-ascii")
                }
            };
            let mut done_2 = block(async {
                let as_bytes = world
                    .call(
                        &item(world, &charset, &Val::Int(2)).await?,
                        "encode",
                        Args::new([text("raw-unicode-escape")]),
                    )
                    .await?;
                charset = call(
                    world,
                    "builtins:str",
                    Args::new([as_bytes.clone(), pcharset.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_3) = &done_2 {
                let error_3 = error_3.clone();
                if takes(
                    world,
                    &error_3,
                    &Val::tuple([
                        world.name("builtins:LookupError")?,
                        world.name("builtins:UnicodeError")?,
                    ]),
                )
                .await?
                {
                    done_2 = block(async {
                        charset = item(world, &charset, &Val::Int(2)).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_2?;
        }
        let mut done_4 = block(async {
            world
                .call(&charset, "encode", Args::new([text("us-ascii")]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:UnicodeError")?).await? {
                done_4 = block(async {
                    return Ok(Flow::Return(failobj.clone()));
                })
                .await;
            }
        }
        match done_4? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        world.call(&charset, "lower", Args::default()).await
    })
}

/// `email.message:Message.get_charsets`
fn message_get_charsets(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let failobj = locals.take("failobj");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 =
                Each::of(world, &world.call(&this, "walk", Args::default()).await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let part = thing_3;
                all_1.push(
                    world
                        .call(&part, "get_content_charset", Args::new([failobj.clone()]))
                        .await?,
                );
            }
            all_1
        }))
    })
}

/// `email.message:Message.get_content_disposition`
fn message_get_content_disposition(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let value = world
            .call(&this, "get", Args::new([text("content-disposition")]))
            .await?;
        if value.is_none() {
            return Ok(Val::None);
        }
        let c_d = world
            .call(
                &item(
                    world,
                    &call(
                        world,
                        "email.message:_splitparam",
                        Args::new([value.clone()]),
                    )
                    .await?,
                    &Val::Int(0),
                )
                .await?,
                "lower",
                Args::default(),
            )
            .await?;
        Ok(c_d.clone())
    })
}

/// `email.message:MIMEPart.__init__`
fn mimepart_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut policy = locals.take("policy");
        if policy.is_none() {
            let default = world.look_up("email.policy:default").await?;
            policy = default.clone();
        }
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([world.class_value("email.message:MIMEPart"), this.clone()]),
                )
                .await?,
                "__init__",
                Args::new([policy.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `email.message:MIMEPart.as_string`
fn mimepart_as_string(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let unixfrom = locals.take("unixfrom");
        let mut maxheaderlen = locals.take("maxheaderlen");
        let mut policy = locals.take("policy");
        policy = if policy.is_none() {
            world.get(&this, "policy").await?
        } else {
            policy.clone()
        };
        if maxheaderlen.is_none() {
            maxheaderlen = world.get(&policy, "max_line_length").await?;
        }
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([world.class_value("email.message:MIMEPart"), this.clone()]),
                )
                .await?,
                "as_string",
                Args::new([unixfrom.clone(), maxheaderlen.clone(), policy.clone()]),
            )
            .await
    })
}

/// `email.message:MIMEPart.__str__`
fn mimepart_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "as_string",
                Args::default().with(
                    "policy",
                    world
                        .call(
                            &world.get(&this, "policy").await?,
                            "clone",
                            Args::default().with("utf8", Val::Bool(true)),
                        )
                        .await?,
                ),
            )
            .await
    })
}

/// `email.message:MIMEPart.is_attachment`
fn mimepart_is_attachment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let c_d = world
            .call(&this, "get", Args::new([text("content-disposition")]))
            .await?;
        Ok(if c_d.is_none() {
            Val::Bool(false)
        } else {
            Val::Bool(
                equal(
                    world,
                    &world.get(&c_d, "content_disposition").await?,
                    &text("attachment"),
                )
                .await?,
            )
        })
    })
}

/// `email.message:MIMEPart._find_body`
fn mimepart_find_body(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let part = locals.take("part");
        let preferencelist = locals.take("preferencelist");
        if world
            .is_true(&world.call(&part, "is_attachment", Args::default()).await?)
            .await?
        {
            return Ok(Val::None);
        }
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(
                    &world
                        .call(&part, "get_content_type", Args::default())
                        .await?,
                    "split",
                    Args::new([text("/")]),
                )
                .await?,
        )
        .await?;
        let maintype = part_1;
        let subtype = part_2;
        if equal(world, &maintype, &text("text")).await? {
            if contains(world, &preferencelist, &subtype).await? {
                locals
                    .give(Val::tuple([
                        world
                            .call(&preferencelist, "index", Args::new([subtype.clone()]))
                            .await?,
                        part.clone(),
                    ]))
                    .await?;
            }
            return Ok(Val::None);
        }
        if (!equal(world, &maintype, &text("multipart")).await?)
            || !(world
                .is_true(&world.call(&this, "is_multipart", Args::default()).await?)
                .await?)
        {
            return Ok(Val::None);
        }
        let mut subpart = Val::None;
        if !equal(world, &subtype, &text("related")).await? {
            let mut each_3 = Each::of(
                world,
                &world.call(&part, "iter_parts", Args::default()).await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                subpart = thing_4;
                drop({
                    let mut each_5 = Each::of(
                        world,
                        &world
                            .call(
                                &this,
                                "_find_body",
                                Args::new([subpart.clone(), preferencelist.clone()]),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        locals.give(thing_6).await?;
                    }
                    Val::None
                });
            }
            return Ok(Val::None);
        }
        if contains(world, &preferencelist, &text("related")).await? {
            locals
                .give(Val::tuple([
                    world
                        .call(&preferencelist, "index", Args::new([text("related")]))
                        .await?,
                    part.clone(),
                ]))
                .await?;
        }
        let mut candidate = Val::None;
        let start = world
            .call(&part, "get_param", Args::new([text("start")]))
            .await?;
        if world.is_true(&start).await? {
            let mut each_7 = Each::of(
                world,
                &world.call(&part, "iter_parts", Args::default()).await?,
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                subpart = thing_8;
                if equal(
                    world,
                    &item(world, &subpart, &text("content-id")).await?,
                    &start,
                )
                .await?
                {
                    candidate = subpart.clone();
                    break;
                }
            }
        }
        if candidate.is_none() {
            let subparts = world.call(&part, "get_payload", Args::default()).await?;
            candidate = if world.is_true(&subparts).await? {
                item(world, &subparts, &Val::Int(0)).await?
            } else {
                Val::None
            };
        }
        if !candidate.is_none() {
            drop({
                let mut each_9 = Each::of(
                    world,
                    &world
                        .call(
                            &this,
                            "_find_body",
                            Args::new([candidate.clone(), preferencelist.clone()]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    locals.give(thing_10).await?;
                }
                Val::None
            });
        }
        Ok(Val::None)
    })
}

/// `email.message:MIMEPart.get_body`
fn mimepart_get_body(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let preferencelist = locals.take("preferencelist");
        let mut best_prio =
            call(world, "builtins:len", Args::new([preferencelist.clone()])).await?;
        let mut body = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &this,
                    "_find_body",
                    Args::new([this.clone(), preferencelist.clone()]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let prio = part_3;
            let part = part_4;
            if ordered(world, &prio, &best_prio, std::cmp::Ordering::is_lt).await? {
                best_prio = prio.clone();
                body = part.clone();
                if equal(world, &prio, &Val::Int(0)).await? {
                    break;
                }
            }
        }
        Ok(body.clone())
    })
}

/// `email.message:MIMEPart.iter_attachments`
fn mimepart_iter_attachments(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(
                    &world
                        .call(&this, "get_content_type", Args::default())
                        .await?,
                    "split",
                    Args::new([text("/")]),
                )
                .await?,
        )
        .await?;
        let mut maintype = part_1;
        let mut subtype = part_2;
        if (!equal(world, &maintype, &text("multipart")).await?)
            || (equal(world, &subtype, &text("alternative")).await?)
        {
            return Ok(Val::None);
        }
        let payload = world.call(&this, "get_payload", Args::default()).await?;
        let mut parts = Val::None;
        let mut done_3 = block(async {
            parts = world.call(&payload, "copy", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:AttributeError")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let mut part = Val::None;
        if (equal(world, &maintype, &text("multipart")).await?)
            && (equal(world, &subtype, &text("related")).await?)
        {
            let start = world
                .call(&this, "get_param", Args::new([text("start")]))
                .await?;
            if world.is_true(&start).await? {
                let mut found = Val::Bool(false);
                let attachments = list(vec![]);
                let mut each_5 = Each::of(world, &parts).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    part = thing_6;
                    if equal(
                        world,
                        &world
                            .call(&part, "get", Args::new([text("content-id")]))
                            .await?,
                        &start,
                    )
                    .await?
                    {
                        found = Val::Bool(true);
                    } else {
                        world
                            .call(&attachments, "append", Args::new([part.clone()]))
                            .await?;
                    }
                }
                if world.is_true(&found).await? {
                    drop({
                        let mut each_7 = Each::of(world, &attachments).await?;
                        while let Some(thing_8) = each_7.next(world).await? {
                            locals.give(thing_8).await?;
                        }
                        Val::None
                    });
                    return Ok(Val::None);
                }
            }
            world.call(&parts, "pop", Args::new([Val::Int(0)])).await?;
            drop({
                let mut each_9 = Each::of(world, &parts).await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    locals.give(thing_10).await?;
                }
                Val::None
            });
            return Ok(Val::None);
        }
        let seen = list(vec![]);
        let mut each_11 = Each::of(world, &parts).await?;
        while let Some(thing_12) = each_11.next(world).await? {
            part = thing_12;
            let [part_13, part_14] = unpack(
                world,
                &world
                    .call(
                        &world
                            .call(&part, "get_content_type", Args::default())
                            .await?,
                        "split",
                        Args::new([text("/")]),
                    )
                    .await?,
            )
            .await?;
            maintype = part_13;
            subtype = part_14;
            if (contains(
                world,
                &world.get(&this, "_body_types").await?,
                &Val::tuple([maintype.clone(), subtype.clone()]),
            )
            .await?)
                && !(world
                    .is_true(&world.call(&part, "is_attachment", Args::default()).await?)
                    .await?)
                && (!contains(world, &seen, &subtype).await?)
            {
                world
                    .call(&seen, "append", Args::new([subtype.clone()]))
                    .await?;
                continue;
            }
            locals.give(part.clone()).await?;
        }
        Ok(Val::None)
    })
}

/// `email.message:MIMEPart.iter_parts`
fn mimepart_iter_parts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(&world.call(&this, "is_multipart", Args::default()).await?)
            .await?
        {
            drop({
                let mut each_1 = Each::of(
                    world,
                    &world.call(&this, "get_payload", Args::default()).await?,
                )
                .await?;
                while let Some(thing_2) = each_1.next(world).await? {
                    locals.give(thing_2).await?;
                }
                Val::None
            });
        }
        Ok(Val::None)
    })
}

/// `email.message:MIMEPart.get_content`
fn mimepart_get_content(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let args_ = locals.take("args");
        let mut content_manager = locals.take("content_manager");
        let kw = locals.take("kw");
        if content_manager.is_none() {
            content_manager = world.get(&this, "policy.content_manager").await?;
        }
        world
            .call(
                &content_manager,
                "get_content",
                Args::new([this.clone()])
                    .all(&args_, world)
                    .await?
                    .all_named(&kw, world)
                    .await?,
            )
            .await
    })
}

/// `email.message:MIMEPart.set_content`
fn mimepart_set_content(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let args_ = locals.take("args");
        let mut content_manager = locals.take("content_manager");
        let kw = locals.take("kw");
        if content_manager.is_none() {
            content_manager = world.get(&this, "policy.content_manager").await?;
        }
        world
            .call(
                &content_manager,
                "set_content",
                Args::new([this.clone()])
                    .all(&args_, world)
                    .await?
                    .all_named(&kw, world)
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `email.message:MIMEPart._make_multipart`
fn mimepart_make_multipart(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let subtype = locals.take("subtype");
        let mut disallowed_subtypes = locals.take("disallowed_subtypes");
        let boundary = locals.take("boundary");
        if equal(
            world,
            &world
                .call(&this, "get_content_maintype", Args::default())
                .await?,
            &text("multipart"),
        )
        .await?
        {
            let existing_subtype = world
                .call(&this, "get_content_subtype", Args::default())
                .await?;
            disallowed_subtypes = op(
                world,
                Op::Add,
                &disallowed_subtypes,
                &Val::tuple([subtype.clone()]),
            )
            .await?;
            if contains(world, &disallowed_subtypes, &existing_subtype).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([world
                            .call(
                                &text("Cannot convert {} to {}"),
                                "format",
                                Args::new([existing_subtype.clone(), subtype.clone()]),
                            )
                            .await?]),
                    )
                    .await?,
                )
                .await);
            }
        }
        let keep_headers = list(vec![]);
        let part_headers = list(vec![]);
        let mut each_1 = Each::of(world, &world.get(&this, "_headers").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let name = part_3;
            let value = part_4;
            if world
                .is_true(
                    &world
                        .call(
                            &world.call(&name, "lower", Args::default()).await?,
                            "startswith",
                            Args::new([text("content-")]),
                        )
                        .await?,
                )
                .await?
            {
                world
                    .call(
                        &part_headers,
                        "append",
                        Args::new([Val::tuple([name.clone(), value.clone()])]),
                    )
                    .await?;
            } else {
                world
                    .call(
                        &keep_headers,
                        "append",
                        Args::new([Val::tuple([name.clone(), value.clone()])]),
                    )
                    .await?;
            }
        }
        if world.is_true(&part_headers).await? {
            let part = world
                .call(
                    &call(world, "builtins:type", Args::new([this.clone()])).await?,
                    "__call__",
                    Args::default().with("policy", world.get(&this, "policy").await?),
                )
                .await?;
            world.set(&part, "_headers", part_headers.clone()).await?;
            world
                .set(&part, "_payload", world.get(&this, "_payload").await?)
                .await?;
            world
                .set(&this, "_payload", list(vec![part.clone()]))
                .await?;
        } else {
            world.set(&this, "_payload", list(vec![])).await?;
        }
        world.set(&this, "_headers", keep_headers.clone()).await?;
        put_item(
            world,
            &this,
            &text("Content-Type"),
            op(world, Op::Add, &text("multipart/"), &subtype).await?,
        )
        .await?;
        if !boundary.is_none() {
            world
                .call(
                    &this,
                    "set_param",
                    Args::new([text("boundary"), boundary.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `email.message:MIMEPart.make_related`
fn mimepart_make_related(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let boundary = locals.take("boundary");
        world
            .call(
                &this,
                "_make_multipart",
                Args::new([
                    text("related"),
                    Val::tuple([text("alternative"), text("mixed")]),
                    boundary.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `email.message:MIMEPart.make_alternative`
fn mimepart_make_alternative(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let boundary = locals.take("boundary");
        world
            .call(
                &this,
                "_make_multipart",
                Args::new([
                    text("alternative"),
                    Val::tuple([text("mixed")]),
                    boundary.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `email.message:MIMEPart.make_mixed`
fn mimepart_make_mixed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let boundary = locals.take("boundary");
        world
            .call(
                &this,
                "_make_multipart",
                Args::new([text("mixed"), Val::tuple([]), boundary.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `email.message:MIMEPart._add_multipart`
fn mimepart_add_multipart(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let subtype = locals.take("_subtype");
        let args_ = locals.take("args");
        let disp = locals.take("_disp");
        let kw = locals.take("kw");
        if (!equal(
            world,
            &world
                .call(&this, "get_content_maintype", Args::default())
                .await?,
            &text("multipart"),
        )
        .await?)
            || (!equal(
                world,
                &world
                    .call(&this, "get_content_subtype", Args::default())
                    .await?,
                &subtype,
            )
            .await?)
        {
            world
                .call(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            this.clone(),
                            op(world, Op::Add, &text("make_"), &subtype).await?,
                        ]),
                    )
                    .await?,
                    "__call__",
                    Args::default(),
                )
                .await?;
        }
        let part = world
            .call(
                &call(world, "builtins:type", Args::new([this.clone()])).await?,
                "__call__",
                Args::default().with("policy", world.get(&this, "policy").await?),
            )
            .await?;
        world
            .call(
                &part,
                "set_content",
                Args::default()
                    .all(&args_, world)
                    .await?
                    .all_named(&kw, world)
                    .await?,
            )
            .await?;
        if world.is_true(&disp).await?
            && (!contains(world, &part, &text("content-disposition")).await?)
        {
            put_item(world, &part, &text("Content-Disposition"), disp.clone()).await?;
        }
        world
            .call(&this, "attach", Args::new([part.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `email.message:MIMEPart.add_related`
fn mimepart_add_related(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let args_ = locals.take("args");
        let kw = locals.take("kw");
        world
            .call(
                &this,
                "_add_multipart",
                Args::new([text("related")])
                    .all(&args_, world)
                    .await?
                    .with("_disp", text("inline"))
                    .all_named(&kw, world)
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `email.message:MIMEPart.add_alternative`
fn mimepart_add_alternative(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let args_ = locals.take("args");
        let kw = locals.take("kw");
        world
            .call(
                &this,
                "_add_multipart",
                Args::new([text("alternative")])
                    .all(&args_, world)
                    .await?
                    .all_named(&kw, world)
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `email.message:MIMEPart.add_attachment`
fn mimepart_add_attachment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let args_ = locals.take("args");
        let kw = locals.take("kw");
        world
            .call(
                &this,
                "_add_multipart",
                Args::new([text("mixed")])
                    .all(&args_, world)
                    .await?
                    .with("_disp", text("attachment"))
                    .all_named(&kw, world)
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `email.message:MIMEPart.clear`
fn mimepart_clear(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.set(&this, "_headers", list(vec![])).await?;
        world.set(&this, "_payload", Val::None).await?;
        Ok(Val::None)
    })
}

/// `email.message:MIMEPart.clear_content`
fn mimepart_clear_content(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .set(
                &this,
                "_headers",
                list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &world.get(&this, "_headers").await?).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let [part_4, part_5] = unpack(world, &thing_3).await?;
                        let n = part_4;
                        let v = part_5;
                        if !(!(world
                            .is_true(
                                &world
                                    .call(
                                        &world.call(&n, "lower", Args::default()).await?,
                                        "startswith",
                                        Args::new([text("content-")]),
                                    )
                                    .await?,
                            )
                            .await?))
                        {
                            continue;
                        }
                        all_1.push(Val::tuple([n.clone(), v.clone()]));
                    }
                    all_1
                }),
            )
            .await?;
        world.set(&this, "_payload", Val::None).await?;
        Ok(Val::None)
    })
}

/// `email.message:EmailMessage.set_content`
fn email_message_set_content(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let args_ = locals.take("args");
        let kw = locals.take("kw");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("email.message:EmailMessage"),
                        this.clone(),
                    ]),
                )
                .await?,
                "set_content",
                Args::default()
                    .all(&args_, world)
                    .await?
                    .all_named(&kw, world)
                    .await?,
            )
            .await?;
        if !contains(world, &this, &text("MIME-Version")).await? {
            put_item(world, &this, &text("MIME-Version"), text("1.0")).await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("email.message:_splitparam", splitparam),
    code!("email.message:_formatparam", formatparam),
    code!("email.message:_parseparam", parseparam),
    code!("email.message:_unquotevalue", unquotevalue),
    code!("email.message:_decode_uu", decode_uu),
    code!("email.message:Message.__init__", message_init),
    code!("email.message:Message.__str__", message_str),
    code!("email.message:Message.as_string", message_as_string),
    code!("email.message:Message.__bytes__", message_bytes),
    code!("email.message:Message.as_bytes", message_as_bytes),
    code!("email.message:Message.is_multipart", message_is_multipart),
    code!("email.message:Message.set_unixfrom", message_set_unixfrom),
    code!("email.message:Message.get_unixfrom", message_get_unixfrom),
    code!("email.message:Message.attach", message_attach),
    code!("email.message:Message.get_payload", message_get_payload),
    code!("email.message:Message.set_payload", message_set_payload),
    code!("email.message:Message.set_charset", message_set_charset),
    code!("email.message:Message.get_charset", message_get_charset),
    code!("email.message:Message.__len__", message_len),
    code!("email.message:Message.__getitem__", message_getitem),
    code!("email.message:Message.__setitem__", message_setitem),
    code!("email.message:Message.__delitem__", message_delitem),
    code!("email.message:Message.__contains__", message_contains),
    code!("email.message:Message.__iter__", message_iter),
    code!("email.message:Message.keys", message_keys),
    code!("email.message:Message.values", message_values),
    code!("email.message:Message.items", message_items),
    code!("email.message:Message.get", message_get),
    code!("email.message:Message.set_raw", message_set_raw),
    code!("email.message:Message.raw_items", message_raw_items),
    code!("email.message:Message.get_all", message_get_all),
    code!("email.message:Message.add_header", message_add_header),
    code!(
        "email.message:Message.replace_header",
        message_replace_header
    ),
    code!(
        "email.message:Message.get_content_type",
        message_get_content_type
    ),
    code!(
        "email.message:Message.get_content_maintype",
        message_get_content_maintype
    ),
    code!(
        "email.message:Message.get_content_subtype",
        message_get_content_subtype
    ),
    code!(
        "email.message:Message.get_default_type",
        message_get_default_type
    ),
    code!(
        "email.message:Message.set_default_type",
        message_set_default_type
    ),
    code!(
        "email.message:Message._get_params_preserve",
        message_get_params_preserve
    ),
    code!("email.message:Message.get_params", message_get_params),
    code!("email.message:Message.get_param", message_get_param),
    code!("email.message:Message.set_param", message_set_param),
    code!("email.message:Message.del_param", message_del_param),
    code!("email.message:Message.set_type", message_set_type),
    code!("email.message:Message.get_filename", message_get_filename),
    code!("email.message:Message.get_boundary", message_get_boundary),
    code!("email.message:Message.set_boundary", message_set_boundary),
    code!(
        "email.message:Message.get_content_charset",
        message_get_content_charset
    ),
    code!("email.message:Message.get_charsets", message_get_charsets),
    code!(
        "email.message:Message.get_content_disposition",
        message_get_content_disposition
    ),
    code!("email.message:MIMEPart.__init__", mimepart_init),
    code!("email.message:MIMEPart.as_string", mimepart_as_string),
    code!("email.message:MIMEPart.__str__", mimepart_str),
    code!(
        "email.message:MIMEPart.is_attachment",
        mimepart_is_attachment
    ),
    code!("email.message:MIMEPart._find_body", mimepart_find_body),
    code!("email.message:MIMEPart.get_body", mimepart_get_body),
    code!(
        "email.message:MIMEPart.iter_attachments",
        mimepart_iter_attachments
    ),
    code!("email.message:MIMEPart.iter_parts", mimepart_iter_parts),
    code!("email.message:MIMEPart.get_content", mimepart_get_content),
    code!("email.message:MIMEPart.set_content", mimepart_set_content),
    code!(
        "email.message:MIMEPart._make_multipart",
        mimepart_make_multipart
    ),
    code!("email.message:MIMEPart.make_related", mimepart_make_related),
    code!(
        "email.message:MIMEPart.make_alternative",
        mimepart_make_alternative
    ),
    code!("email.message:MIMEPart.make_mixed", mimepart_make_mixed),
    code!(
        "email.message:MIMEPart._add_multipart",
        mimepart_add_multipart
    ),
    code!("email.message:MIMEPart.add_related", mimepart_add_related),
    code!(
        "email.message:MIMEPart.add_alternative",
        mimepart_add_alternative
    ),
    code!(
        "email.message:MIMEPart.add_attachment",
        mimepart_add_attachment
    ),
    code!("email.message:MIMEPart.clear", mimepart_clear),
    code!(
        "email.message:MIMEPart.clear_content",
        mimepart_clear_content
    ),
    code!(
        "email.message:EmailMessage.set_content",
        email_message_set_content
    ),
];
