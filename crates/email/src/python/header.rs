//! `email.header` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `email.header:decode_header`
fn decode_header(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let header = locals.take("header");
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([header.clone(), text("_chunks")]),
                )
                .await?,
            )
            .await?
        {
            return Ok(list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &world.get(&header, "_chunks").await?).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let string = part_4;
                    let charset_2 = part_5;
                    all_1.push(Val::tuple([
                        call(
                            world,
                            "email.charset:_encode",
                            Args::new([
                                string.clone(),
                                call(world, "builtins:str", Args::new([charset_2.clone()])).await?,
                            ]),
                        )
                        .await?,
                        call(world, "builtins:str", Args::new([charset_2.clone()])).await?,
                    ]));
                }
                all_1
            }));
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &world.look_up("email.header:ecre").await?,
                        "search",
                        Args::new([header.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(list(vec![Val::tuple([header.clone(), Val::None])]));
        }
        let words = list(vec![]);
        let mut unencoded = Val::None;
        let mut charset = Val::None;
        let mut encoding = Val::None;
        let mut encoded = Val::None;
        let mut each_6 = Each::of(
            world,
            &world.call(&header, "splitlines", Args::default()).await?,
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let line = thing_7;
            let parts = world
                .call(
                    &world.look_up("email.header:ecre").await?,
                    "split",
                    Args::new([line.clone()]),
                )
                .await?;
            let mut first = Val::Bool(true);
            while world.is_true(&parts).await? {
                unencoded = world.call(&parts, "pop", Args::new([Val::Int(0)])).await?;
                if world.is_true(&first).await? {
                    unencoded = world.call(&unencoded, "lstrip", Args::default()).await?;
                    first = Val::Bool(false);
                }
                if world.is_true(&unencoded).await? {
                    world
                        .call(
                            &words,
                            "append",
                            Args::new([Val::tuple([unencoded.clone(), Val::None, Val::None])]),
                        )
                        .await?;
                }
                if world.is_true(&parts).await? {
                    charset = world
                        .call(
                            &world.call(&parts, "pop", Args::new([Val::Int(0)])).await?,
                            "lower",
                            Args::default(),
                        )
                        .await?;
                    encoding = world
                        .call(
                            &world.call(&parts, "pop", Args::new([Val::Int(0)])).await?,
                            "lower",
                            Args::default(),
                        )
                        .await?;
                    encoded = world.call(&parts, "pop", Args::new([Val::Int(0)])).await?;
                    world
                        .call(
                            &words,
                            "append",
                            Args::new([Val::tuple([
                                encoded.clone(),
                                encoding.clone(),
                                charset.clone(),
                            ])]),
                        )
                        .await?;
                }
            }
        }
        let droplist = list(vec![]);
        let mut each_8 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([words.clone()])).await?,
        )
        .await?;
        while let Some(thing_9) = each_8.next(world).await? {
            let [part_10, part_11] = unpack(world, &thing_9).await?;
            let n = part_10;
            let w = part_11;
            if (ordered(world, &n, &Val::Int(1), std::cmp::Ordering::is_gt).await?)
                && world.is_true(&item(world, &w, &Val::Int(1)).await?).await?
                && world
                    .is_true(
                        &item(
                            world,
                            &item(world, &words, &op(world, Op::Sub, &n, &Val::Int(2)).await?)
                                .await?,
                            &Val::Int(1),
                        )
                        .await?,
                    )
                    .await?
                && world
                    .is_true(
                        &world
                            .call(
                                &item(
                                    world,
                                    &item(
                                        world,
                                        &words,
                                        &op(world, Op::Sub, &n, &Val::Int(1)).await?,
                                    )
                                    .await?,
                                    &Val::Int(0),
                                )
                                .await?,
                                "isspace",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?
            {
                world
                    .call(
                        &droplist,
                        "append",
                        Args::new([op(world, Op::Sub, &n, &Val::Int(1)).await?]),
                    )
                    .await?;
            }
        }
        let mut each_12 = Each::of(
            world,
            &call(world, "builtins:reversed", Args::new([droplist.clone()])).await?,
        )
        .await?;
        while let Some(thing_13) = each_12.next(world).await? {
            let d = thing_13;
            remove_item(world, &words, &d).await?;
        }
        let decoded_words = list(vec![]);
        let mut word = Val::None;
        let mut paderr = Val::None;
        let mut each_14 = Each::of(world, &words).await?;
        while let Some(thing_15) = each_14.next(world).await? {
            let [part_16, part_17, part_18] = unpack(world, &thing_15).await?;
            let mut encoded_string = part_16;
            encoding = part_17;
            charset = part_18;
            if encoding.is_none() {
                world
                    .call(
                        &decoded_words,
                        "append",
                        Args::new([Val::tuple([encoded_string.clone(), charset.clone()])]),
                    )
                    .await?;
            } else if equal(world, &encoding, &text("q")).await? {
                word = call(
                    world,
                    "email.quoprimime:header_decode",
                    Args::new([encoded_string.clone()]),
                )
                .await?;
                world
                    .call(
                        &decoded_words,
                        "append",
                        Args::new([Val::tuple([word.clone(), charset.clone()])]),
                    )
                    .await?;
            } else if equal(world, &encoding, &text("b")).await? {
                paderr = op(
                    world,
                    Op::Mod,
                    &call(world, "builtins:len", Args::new([encoded_string.clone()])).await?,
                    &Val::Int(4),
                )
                .await?;
                if world.is_true(&paderr).await? {
                    encoded_string = change(
                        world,
                        Op::Add,
                        &encoded_string,
                        &item(
                            world,
                            &text("==="),
                            &slice(
                                world,
                                Val::None,
                                op(world, Op::Sub, &Val::Int(4), &paderr).await?,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                    )
                    .await?;
                }
                let mut done_19 = block(async {
                    word = call(
                        world,
                        "email.base64mime:decode",
                        Args::new([encoded_string.clone()]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_20) = &done_19 {
                    let error_20 = error_20.clone();
                    if takes(world, &error_20, &world.look_up("binascii:Error").await?).await? {
                        done_19 = block(async {
                            return Err(raised(
                                world,
                                &call(
                                    world,
                                    "email.header:HeaderParseError",
                                    Args::new([text("Base64 decoding error")]),
                                )
                                .await?,
                            )
                            .await);
                        })
                        .await;
                    }
                } else if matches!(done_19, Ok(Flow::Next)) {
                    done_19 = block(async {
                        world
                            .call(
                                &decoded_words,
                                "append",
                                Args::new([Val::tuple([word.clone(), charset.clone()])]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
                done_19?;
            } else {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:AssertionError",
                        Args::new([
                            op(world, Op::Add, &text("Unexpected encoding: "), &encoding).await?,
                        ]),
                    )
                    .await?,
                )
                .await);
            }
        }
        let collapsed = list(vec![]);
        let value_21 = Val::None;
        let mut last_word = value_21.clone();
        let mut last_charset = value_21.clone();
        let mut each_22 = Each::of(world, &decoded_words).await?;
        while let Some(thing_23) = each_22.next(world).await? {
            let [part_24, part_25] = unpack(world, &thing_23).await?;
            word = part_24;
            charset = part_25;
            if world
                .is_instance(&word, &world.name("builtins:str")?)
                .await?
            {
                word = call(
                    world,
                    "builtins:bytes",
                    Args::new([word.clone(), text("raw-unicode-escape")]),
                )
                .await?;
            }
            if last_word.is_none() {
                last_word = word.clone();
                last_charset = charset.clone();
            } else if !equal(world, &charset, &last_charset).await? {
                world
                    .call(
                        &collapsed,
                        "append",
                        Args::new([Val::tuple([last_word.clone(), last_charset.clone()])]),
                    )
                    .await?;
                last_word = word.clone();
                last_charset = charset.clone();
            } else if last_charset.is_none() {
                last_word = change(
                    world,
                    Op::Add,
                    &last_word,
                    &op(
                        world,
                        Op::Add,
                        &world.look_up("email.header:BSPACE").await?,
                        &word,
                    )
                    .await?,
                )
                .await?;
            } else {
                last_word = change(world, Op::Add, &last_word, &word).await?;
            }
        }
        world
            .call(
                &collapsed,
                "append",
                Args::new([Val::tuple([last_word.clone(), last_charset.clone()])]),
            )
            .await?;
        Ok(collapsed.clone())
    })
}

/// `email.header:Header.__init__`
fn header_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let s = locals.take("s");
        let mut charset = locals.take("charset");
        let mut maxlinelen = locals.take("maxlinelen");
        let header_name = locals.take("header_name");
        let continuation_ws = locals.take("continuation_ws");
        let errors = locals.take("errors");
        if charset.is_none() {
            charset = world.look_up("email.header:USASCII").await?;
        } else if !(world
            .is_instance(&charset, &world.look_up("email.header:Charset").await?)
            .await?)
        {
            charset = call(world, "email.header:Charset", Args::new([charset.clone()])).await?;
        }
        world.set(&this, "_charset", charset.clone()).await?;
        world
            .set(&this, "_continuation_ws", continuation_ws.clone())
            .await?;
        world.set(&this, "_chunks", list(vec![])).await?;
        if !s.is_none() {
            world
                .call(
                    &this,
                    "append",
                    Args::new([s.clone(), charset.clone(), errors.clone()]),
                )
                .await?;
        }
        if maxlinelen.is_none() {
            maxlinelen = world.look_up("email.header:MAXLINELEN").await?;
        }
        world.set(&this, "_maxlinelen", maxlinelen.clone()).await?;
        if header_name.is_none() {
            world.set(&this, "_headerlen", Val::Int(0)).await?;
        } else {
            world
                .set(
                    &this,
                    "_headerlen",
                    op(
                        world,
                        Op::Add,
                        &call(world, "builtins:len", Args::new([header_name.clone()])).await?,
                        &Val::Int(2),
                    )
                    .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `email.header:Header.__str__`
fn header_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.call(&this, "_normalize", Args::default()).await?;
        let uchunks = list(vec![]);
        let mut lastcs = Val::None;
        let mut lastspace = Val::None;
        let mut original_bytes = Val::None;
        let mut hasspace = Val::None;
        let mut each_1 = Each::of(world, &world.get(&this, "_chunks").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let mut string = part_3;
            let charset = part_4;
            let mut nextcs = charset.clone();
            if equal(
                world,
                &nextcs,
                &world.look_up("email.charset:UNKNOWN8BIT").await?,
            )
            .await?
            {
                original_bytes = world
                    .call(
                        &string,
                        "encode",
                        Args::new([text("ascii"), text("surrogateescape")]),
                    )
                    .await?;
                string = world
                    .call(
                        &original_bytes,
                        "decode",
                        Args::new([text("ascii"), text("replace")]),
                    )
                    .await?;
            }
            if world.is_true(&uchunks).await? {
                hasspace = {
                    let first_5 = string.clone();
                    if world.is_true(&first_5).await? {
                        world
                            .call(
                                &this,
                                "_nonctext",
                                Args::new([item(world, &string, &Val::Int(0)).await?]),
                            )
                            .await?
                    } else {
                        first_5
                    }
                };
                if !contains(world, &Val::tuple([Val::None, text("us-ascii")]), &lastcs).await? {
                    if (contains(world, &Val::tuple([Val::None, text("us-ascii")]), &nextcs)
                        .await?)
                        && !world.is_true(&hasspace).await?
                    {
                        world
                            .call(
                                &uchunks,
                                "append",
                                Args::new([world.look_up("email.header:SPACE").await?]),
                            )
                            .await?;
                        nextcs = Val::None;
                    }
                } else if (!contains(world, &Val::tuple([Val::None, text("us-ascii")]), &nextcs)
                    .await?)
                    && !world.is_true(&lastspace).await?
                {
                    world
                        .call(
                            &uchunks,
                            "append",
                            Args::new([world.look_up("email.header:SPACE").await?]),
                        )
                        .await?;
                }
            }
            lastspace = {
                let first_6 = string.clone();
                if world.is_true(&first_6).await? {
                    world
                        .call(
                            &this,
                            "_nonctext",
                            Args::new([item(world, &string, &Val::Int(-1)).await?]),
                        )
                        .await?
                } else {
                    first_6
                }
            };
            lastcs = nextcs.clone();
            world
                .call(&uchunks, "append", Args::new([string.clone()]))
                .await?;
        }
        world
            .call(
                &world.look_up("email.header:EMPTYSTRING").await?,
                "join",
                Args::new([uchunks.clone()]),
            )
            .await
    })
}

/// `email.header:Header.__eq__`
fn header_eq(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let other = locals.take("other");
        Ok(Val::Bool(
            equal(
                world,
                &other,
                &call(world, "builtins:str", Args::new([this.clone()])).await?,
            )
            .await?,
        ))
    })
}

/// `email.header:Header.append`
fn header_append(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut s = locals.take("s");
        let mut charset = locals.take("charset");
        let errors = locals.take("errors");
        if charset.is_none() {
            charset = world.get(&this, "_charset").await?;
        } else if !(world
            .is_instance(&charset, &world.look_up("email.header:Charset").await?)
            .await?)
        {
            charset = call(world, "email.header:Charset", Args::new([charset.clone()])).await?;
        }
        if !(world.is_instance(&s, &world.name("builtins:str")?).await?) {
            let input_charset = {
                let first_1 = world.get(&charset, "input_codec").await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("us-ascii")
                }
            };
            if equal(
                world,
                &input_charset,
                &world.look_up("email.charset:UNKNOWN8BIT").await?,
            )
            .await?
            {
                s = world
                    .call(
                        &s,
                        "decode",
                        Args::new([text("us-ascii"), text("surrogateescape")]),
                    )
                    .await?;
            } else {
                s = world
                    .call(
                        &s,
                        "decode",
                        Args::new([input_charset.clone(), errors.clone()]),
                    )
                    .await?;
            }
        }
        let output_charset = {
            let first_2 = world.get(&charset, "output_codec").await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                text("us-ascii")
            }
        };
        if !equal(
            world,
            &output_charset,
            &world.look_up("email.charset:UNKNOWN8BIT").await?,
        )
        .await?
        {
            let mut done_3 = block(async {
                world
                    .call(
                        &s,
                        "encode",
                        Args::new([output_charset.clone(), errors.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:UnicodeEncodeError")?).await? {
                    done_3 = block(async {
                        if !equal(world, &output_charset, &text("us-ascii")).await? {
                            return Err(error_4.clone());
                        }
                        charset = world.look_up("email.header:UTF8").await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_3?;
        }
        world
            .call(
                &world.get(&this, "_chunks").await?,
                "append",
                Args::new([Val::tuple([s.clone(), charset.clone()])]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `email.header:Header._nonctext`
fn header_nonctext(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok({
            let first_1 = world.call(&s, "isspace", Args::default()).await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Bool(
                    contains(world, &Val::tuple([text("("), text(")"), text("\\")]), &s).await?,
                )
            }
        })
    })
}

/// `email.header:Header.encode`
fn header_encode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let splitchars = locals.take("splitchars");
        let mut maxlinelen = locals.take("maxlinelen");
        let linesep = locals.take("linesep");
        world.call(&this, "_normalize", Args::default()).await?;
        if maxlinelen.is_none() {
            maxlinelen = world.get(&this, "_maxlinelen").await?;
        }
        if equal(world, &maxlinelen, &Val::Int(0)).await? {
            maxlinelen = Val::Int(1_000_000);
        }
        let formatter = call(
            world,
            "email.header:_ValueFormatter",
            Args::new([
                world.get(&this, "_headerlen").await?,
                maxlinelen.clone(),
                world.get(&this, "_continuation_ws").await?,
                splitchars.clone(),
            ]),
        )
        .await?;
        let mut lastcs = Val::None;
        let value_1 = Val::None;
        let mut hasspace = value_1.clone();
        let mut lastspace = value_1.clone();
        let mut line = Val::None;
        let mut sline = Val::None;
        let mut fws = Val::None;
        let mut each_2 = Each::of(world, &world.get(&this, "_chunks").await?).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5] = unpack(world, &thing_3).await?;
            let string = part_4;
            let charset = part_5;
            if !hasspace.is_none() {
                hasspace = {
                    let first_6 = string.clone();
                    if world.is_true(&first_6).await? {
                        world
                            .call(
                                &this,
                                "_nonctext",
                                Args::new([item(world, &string, &Val::Int(0)).await?]),
                            )
                            .await?
                    } else {
                        first_6
                    }
                };
                if !contains(world, &Val::tuple([Val::None, text("us-ascii")]), &lastcs).await? {
                    if !world.is_true(&hasspace).await?
                        || (!contains(world, &Val::tuple([Val::None, text("us-ascii")]), &charset)
                            .await?)
                    {
                        world
                            .call(&formatter, "add_transition", Args::default())
                            .await?;
                    }
                } else if (!contains(world, &Val::tuple([Val::None, text("us-ascii")]), &charset)
                    .await?)
                    && !world.is_true(&lastspace).await?
                {
                    world
                        .call(&formatter, "add_transition", Args::default())
                        .await?;
                }
            }
            lastspace = {
                let first_7 = string.clone();
                if world.is_true(&first_7).await? {
                    world
                        .call(
                            &this,
                            "_nonctext",
                            Args::new([item(world, &string, &Val::Int(-1)).await?]),
                        )
                        .await?
                } else {
                    first_7
                }
            };
            lastcs = charset.clone();
            hasspace = Val::Bool(false);
            let lines = world.call(&string, "splitlines", Args::default()).await?;
            if world.is_true(&lines).await? {
                world
                    .call(
                        &formatter,
                        "feed",
                        Args::new([
                            text(""),
                            item(world, &lines, &Val::Int(0)).await?,
                            charset.clone(),
                        ]),
                    )
                    .await?;
            } else {
                world
                    .call(
                        &formatter,
                        "feed",
                        Args::new([text(""), text(""), charset.clone()]),
                    )
                    .await?;
            }
            let mut each_8 = Each::of(
                world,
                &item(
                    world,
                    &lines,
                    &slice(world, Val::Int(1), Val::None, Val::None).await?,
                )
                .await?,
            )
            .await?;
            while let Some(thing_9) = each_8.next(world).await? {
                line = thing_9;
                world.call(&formatter, "newline", Args::default()).await?;
                if !world.get(&charset, "header_encoding").await?.is_none() {
                    world
                        .call(
                            &formatter,
                            "feed",
                            Args::new([
                                world.get(&this, "_continuation_ws").await?,
                                op(
                                    world,
                                    Op::Add,
                                    &text(" "),
                                    &world.call(&line, "lstrip", Args::default()).await?,
                                )
                                .await?,
                                charset.clone(),
                            ]),
                        )
                        .await?;
                } else {
                    sline = world.call(&line, "lstrip", Args::default()).await?;
                    fws = item(
                        world,
                        &line,
                        &slice(
                            world,
                            Val::None,
                            op(
                                world,
                                Op::Sub,
                                &call(world, "builtins:len", Args::new([line.clone()])).await?,
                                &call(world, "builtins:len", Args::new([sline.clone()])).await?,
                            )
                            .await?,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?;
                    world
                        .call(
                            &formatter,
                            "feed",
                            Args::new([fws.clone(), sline.clone(), charset.clone()]),
                        )
                        .await?;
                }
            }
            if ordered(
                world,
                &call(world, "builtins:len", Args::new([lines.clone()])).await?,
                &Val::Int(1),
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                world.call(&formatter, "newline", Args::default()).await?;
            }
        }
        if world.is_true(&world.get(&this, "_chunks").await?).await? {
            world
                .call(&formatter, "add_transition", Args::default())
                .await?;
        }
        let value = world
            .call(&formatter, "_str", Args::new([linesep.clone()]))
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &world.look_up("email.header:_embedded_header").await?,
                        "search",
                        Args::new([value.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "email.header:HeaderParseError",
                    Args::new([world
                        .call(
                            &text("header value appears to contain an embedded header: {!r}"),
                            "format",
                            Args::new([value.clone()]),
                        )
                        .await?]),
                )
                .await?,
            )
            .await);
        }
        Ok(value.clone())
    })
}

/// `email.header:Header._normalize`
fn header_normalize(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let chunks = list(vec![]);
        let mut last_charset = Val::None;
        let mut last_chunk = list(vec![]);
        let mut each_1 = Each::of(world, &world.get(&this, "_chunks").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let string = part_3;
            let charset = part_4;
            if equal(world, &charset, &last_charset).await? {
                world
                    .call(&last_chunk, "append", Args::new([string.clone()]))
                    .await?;
            } else {
                if !last_charset.is_none() {
                    world
                        .call(
                            &chunks,
                            "append",
                            Args::new([Val::tuple([
                                world
                                    .call(
                                        &world.look_up("email.header:SPACE").await?,
                                        "join",
                                        Args::new([last_chunk.clone()]),
                                    )
                                    .await?,
                                last_charset.clone(),
                            ])]),
                        )
                        .await?;
                }
                last_chunk = list(vec![string.clone()]);
                last_charset = charset.clone();
            }
        }
        if world.is_true(&last_chunk).await? {
            world
                .call(
                    &chunks,
                    "append",
                    Args::new([Val::tuple([
                        world
                            .call(
                                &world.look_up("email.header:SPACE").await?,
                                "join",
                                Args::new([last_chunk.clone()]),
                            )
                            .await?,
                        last_charset.clone(),
                    ])]),
                )
                .await?;
        }
        world.set(&this, "_chunks", chunks.clone()).await?;
        Ok(Val::None)
    })
}

/// `email.header:_ValueFormatter.__init__`
fn value_formatter_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let headerlen = locals.take("headerlen");
        let maxlen = locals.take("maxlen");
        let continuation_ws = locals.take("continuation_ws");
        let splitchars = locals.take("splitchars");
        world.set(&this, "_maxlen", maxlen.clone()).await?;
        world
            .set(&this, "_continuation_ws", continuation_ws.clone())
            .await?;
        world
            .set(
                &this,
                "_continuation_ws_len",
                call(world, "builtins:len", Args::new([continuation_ws.clone()])).await?,
            )
            .await?;
        world.set(&this, "_splitchars", splitchars.clone()).await?;
        world.set(&this, "_lines", list(vec![])).await?;
        world
            .set(
                &this,
                "_current_line",
                call(
                    world,
                    "email.header:_Accumulator",
                    Args::new([headerlen.clone()]),
                )
                .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `email.header:_ValueFormatter._str`
fn value_formatter_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let linesep = locals.take("linesep");
        world.call(&this, "newline", Args::default()).await?;
        world
            .call(
                &linesep,
                "join",
                Args::new([world.get(&this, "_lines").await?]),
            )
            .await
    })
}

/// `email.header:_ValueFormatter.__str__`
fn value_formatter_str_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "_str",
                Args::new([world.look_up("email.header:NL").await?]),
            )
            .await
    })
}

/// `email.header:_ValueFormatter.newline`
fn value_formatter_newline(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let end_of_line = world
            .call(
                &world.get(&this, "_current_line").await?,
                "pop",
                Args::default(),
            )
            .await?;
        if !equal(world, &end_of_line, &Val::tuple([text(" "), text("")])).await? {
            world
                .call(
                    &world.get(&this, "_current_line").await?,
                    "push",
                    Args::default().all(&end_of_line, world).await?,
                )
                .await?;
        }
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "_current_line").await?]),
            )
            .await?,
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            if world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "_current_line").await?,
                            "is_onlyws",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
                && world.is_true(&world.get(&this, "_lines").await?).await?
            {
                let own_1 = world.get(&this, "_lines").await?;
                let index_2 = Val::Int(-1);
                let new = change(
                    world,
                    Op::Add,
                    &item(world, &own_1, &index_2).await?,
                    &call(
                        world,
                        "builtins:str",
                        Args::new([world.get(&this, "_current_line").await?]),
                    )
                    .await?,
                )
                .await?;
                put_item(world, &own_1, &index_2, new).await?;
            } else {
                world
                    .call(
                        &world.get(&this, "_lines").await?,
                        "append",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([world.get(&this, "_current_line").await?]),
                        )
                        .await?]),
                    )
                    .await?;
            }
        }
        world
            .call(
                &world.get(&this, "_current_line").await?,
                "reset",
                Args::default(),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `email.header:_ValueFormatter.add_transition`
fn value_formatter_add_transition(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.get(&this, "_current_line").await?,
                "push",
                Args::new([text(" "), text("")]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `email.header:_ValueFormatter.feed`
fn value_formatter_feed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let fws = locals.take("fws");
        let string = locals.take("string");
        let charset = locals.take("charset");
        if world.get(&charset, "header_encoding").await?.is_none() {
            world
                .call(
                    &this,
                    "_ascii_split",
                    Args::new([
                        fws.clone(),
                        string.clone(),
                        world.get(&this, "_splitchars").await?,
                    ]),
                )
                .await?;
            return Ok(Val::None);
        }
        let encoded_lines = world
            .call(
                &charset,
                "header_encode_lines",
                Args::new([
                    string.clone(),
                    world.call(&this, "_maxlengths", Args::default()).await?,
                ]),
            )
            .await?;
        let mut first_line = Val::None;
        let mut done_1 = block(async {
            first_line = world
                .call(&encoded_lines, "pop", Args::new([Val::Int(0)]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:IndexError")?).await? {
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
        if !first_line.is_none() {
            world
                .call(
                    &this,
                    "_append_chunk",
                    Args::new([fws.clone(), first_line.clone()]),
                )
                .await?;
        }
        let mut last_line = Val::None;
        let mut done_3 = block(async {
            last_line = world.call(&encoded_lines, "pop", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:IndexError")?).await? {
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
        world.call(&this, "newline", Args::default()).await?;
        world
            .call(
                &world.get(&this, "_current_line").await?,
                "push",
                Args::new([
                    world.get(&this, "_continuation_ws").await?,
                    last_line.clone(),
                ]),
            )
            .await?;
        let mut each_5 = Each::of(world, &encoded_lines).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let line = thing_6;
            world
                .call(
                    &world.get(&this, "_lines").await?,
                    "append",
                    Args::new([op(
                        world,
                        Op::Add,
                        &world.get(&this, "_continuation_ws").await?,
                        &line,
                    )
                    .await?]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `email.header:_ValueFormatter._maxlengths`
fn value_formatter_maxlengths(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        locals
            .give(
                op(
                    world,
                    Op::Sub,
                    &world.get(&this, "_maxlen").await?,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([world.get(&this, "_current_line").await?]),
                    )
                    .await?,
                )
                .await?,
            )
            .await?;
        loop {
            locals
                .give(
                    op(
                        world,
                        Op::Sub,
                        &world.get(&this, "_maxlen").await?,
                        &world.get(&this, "_continuation_ws_len").await?,
                    )
                    .await?,
                )
                .await?;
        }
    })
}

/// `email.header:_ValueFormatter._ascii_split`
fn value_formatter_ascii_split(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut fws = locals.take("fws");
        let string = locals.take("string");
        let parts = call(
            world,
            "re:split",
            Args::new([
                op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &text("(["),
                        &world.look_up("email.header:FWS").await?,
                    )
                    .await?,
                    &text("]+)"),
                )
                .await?,
                op(world, Op::Add, &fws, &string).await?,
            ]),
        )
        .await?;
        if world
            .is_true(&item(world, &parts, &Val::Int(0)).await?)
            .await?
        {
            let new_1 = list(vec![text("")]);
            put_item(
                world,
                &parts,
                &slice(world, Val::None, Val::Int(0), Val::None).await?,
                new_1,
            )
            .await?;
        } else {
            world.call(&parts, "pop", Args::new([Val::Int(0)])).await?;
        }
        let mut each_2 = Each::of(
            world,
            &call(
                world,
                "builtins:zip",
                Args::default()
                    .all(
                        &op(
                            world,
                            Op::Mul,
                            &list(vec![
                                call(world, "builtins:iter", Args::new([parts.clone()])).await?,
                            ]),
                            &Val::Int(2),
                        )
                        .await?,
                        world,
                    )
                    .await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5] = unpack(world, &thing_3).await?;
            fws = part_4;
            let part = part_5;
            world
                .call(
                    &this,
                    "_append_chunk",
                    Args::new([fws.clone(), part.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `email.header:_ValueFormatter._append_chunk`
fn value_formatter_append_chunk(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut fws = locals.take("fws");
        let string = locals.take("string");
        world
            .call(
                &world.get(&this, "_current_line").await?,
                "push",
                Args::new([fws.clone(), string.clone()]),
            )
            .await?;
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "_current_line").await?]),
            )
            .await?,
            &world.get(&this, "_maxlen").await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            let mut i = Val::None;
            let mut prevpart = Val::None;
            let mut part = Val::None;
            let mut each_1 = Each::of(world, &world.get(&this, "_splitchars").await?).await?;
            let is_ended_10 = 'whole_3: {
                while let Some(thing_2) = each_1.next(world).await? {
                    let ch = thing_2;
                    let mut each_4 = Each::of(
                        world,
                        &call(
                            world,
                            "builtins:range",
                            Args::new([
                                op(
                                    world,
                                    Op::Sub,
                                    &world
                                        .call(
                                            &world.get(&this, "_current_line").await?,
                                            "part_count",
                                            Args::default(),
                                        )
                                        .await?,
                                    &Val::Int(1),
                                )
                                .await?,
                                Val::Int(0),
                                Val::Int(-1),
                            ]),
                        )
                        .await?,
                    )
                    .await?;
                    let is_ended_7 = 'whole_6: {
                        while let Some(thing_5) = each_4.next(world).await? {
                            i = thing_5;
                            if world
                                .is_true(&world.call(&ch, "isspace", Args::default()).await?)
                                .await?
                            {
                                fws = item(
                                    world,
                                    &item(world, &world.get(&this, "_current_line").await?, &i)
                                        .await?,
                                    &Val::Int(0),
                                )
                                .await?;
                                if world.is_true(&fws).await?
                                    && (equal(world, &item(world, &fws, &Val::Int(0)).await?, &ch)
                                        .await?)
                                {
                                    break 'whole_6 false;
                                }
                            }
                            prevpart = item(
                                world,
                                &item(
                                    world,
                                    &world.get(&this, "_current_line").await?,
                                    &op(world, Op::Sub, &i, &Val::Int(1)).await?,
                                )
                                .await?,
                                &Val::Int(1),
                            )
                            .await?;
                            if world.is_true(&prevpart).await?
                                && (equal(
                                    world,
                                    &item(world, &prevpart, &Val::Int(-1)).await?,
                                    &ch,
                                )
                                .await?)
                            {
                                break 'whole_6 false;
                            }
                        }
                        true
                    };
                    if is_ended_7 {
                        continue;
                    }
                    break 'whole_3 false;
                }
                true
            };
            if is_ended_10 {
                let [part_8, part_9] = unpack(
                    world,
                    &world
                        .call(
                            &world.get(&this, "_current_line").await?,
                            "pop",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                fws = part_8;
                part = part_9;
                if ordered(
                    world,
                    &world.get(&this, "_current_line._initial_size").await?,
                    &Val::Int(0),
                    std::cmp::Ordering::is_gt,
                )
                .await?
                {
                    world.call(&this, "newline", Args::default()).await?;
                    if !world.is_true(&fws).await? {
                        fws = text(" ");
                    }
                }
                world
                    .call(
                        &world.get(&this, "_current_line").await?,
                        "push",
                        Args::new([fws.clone(), part.clone()]),
                    )
                    .await?;
                return Ok(Val::None);
            }
            let remainder = world
                .call(
                    &world.get(&this, "_current_line").await?,
                    "pop_from",
                    Args::new([i.clone()]),
                )
                .await?;
            world
                .call(
                    &world.get(&this, "_lines").await?,
                    "append",
                    Args::new([call(
                        world,
                        "builtins:str",
                        Args::new([world.get(&this, "_current_line").await?]),
                    )
                    .await?]),
                )
                .await?;
            world
                .call(
                    &world.get(&this, "_current_line").await?,
                    "reset",
                    Args::new([remainder.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `email.header:_Accumulator.__init__`
fn accumulator_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let initial_size = locals.take("initial_size");
        world
            .set(&this, "_initial_size", initial_size.clone())
            .await?;
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([world.class_value("email.header:_Accumulator"), this.clone()]),
                )
                .await?,
                "__init__",
                Args::default(),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `email.header:_Accumulator.push`
fn accumulator_push(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let fws = locals.take("fws");
        let string = locals.take("string");
        world
            .call(
                &this,
                "append",
                Args::new([Val::tuple([fws.clone(), string.clone()])]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `email.header:_Accumulator.pop_from`
fn accumulator_pop_from(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let i = locals.take("i");
        let popped = item(
            world,
            &this,
            &slice(world, i.clone(), Val::None, Val::None).await?,
        )
        .await?;
        let new_1 = list(vec![]);
        put_item(
            world,
            &this,
            &slice(world, i.clone(), Val::None, Val::None).await?,
            new_1,
        )
        .await?;
        Ok(popped.clone())
    })
}

/// `email.header:_Accumulator.pop`
fn accumulator_pop(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if equal(
            world,
            &world.call(&this, "part_count", Args::default()).await?,
            &Val::Int(0),
        )
        .await?
        {
            return Ok(Val::tuple([text(""), text("")]));
        }
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([world.class_value("email.header:_Accumulator"), this.clone()]),
                )
                .await?,
                "pop",
                Args::default(),
            )
            .await
    })
}

/// `email.header:_Accumulator.__len__`
fn accumulator_len(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:sum",
            Args::new([
                list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &this).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let [part_4, part_5] = unpack(world, &thing_3).await?;
                        let fws = part_4;
                        let part = part_5;
                        all_1.push(
                            op(
                                world,
                                Op::Add,
                                &call(world, "builtins:len", Args::new([fws.clone()])).await?,
                                &call(world, "builtins:len", Args::new([part.clone()])).await?,
                            )
                            .await?,
                        );
                    }
                    all_1
                }),
                world.get(&this, "_initial_size").await?,
            ]),
        )
        .await
    })
}

/// `email.header:_Accumulator.__str__`
fn accumulator_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.look_up("email.header:EMPTYSTRING").await?,
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &this).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let [part_4, part_5] = unpack(world, &thing_3).await?;
                        let fws = part_4;
                        let part = part_5;
                        all_1.push(
                            world
                                .call(
                                    &world.look_up("email.header:EMPTYSTRING").await?,
                                    "join",
                                    Args::new([Val::tuple([fws.clone(), part.clone()])]),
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

/// `email.header:_Accumulator.reset`
fn accumulator_reset(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut startval = locals.take("startval");
        if startval.is_none() {
            startval = list(vec![]);
        }
        let new_1 = startval.clone();
        put_item(
            world,
            &this,
            &slice(world, Val::None, Val::None, Val::None).await?,
            new_1,
        )
        .await?;
        world.set(&this, "_initial_size", Val::Int(0)).await?;
        Ok(Val::None)
    })
}

/// `email.header:_Accumulator.is_onlyws`
fn accumulator_is_onlyws(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let first_2 = Val::Bool(
                equal(
                    world,
                    &world.get(&this, "_initial_size").await?,
                    &Val::Int(0),
                )
                .await?,
            );
            if world.is_true(&first_2).await? {
                {
                    let first_1 = Val::Bool(!world.is_true(&this).await?);
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        world
                            .call(
                                &call(world, "builtins:str", Args::new([this.clone()])).await?,
                                "isspace",
                                Args::default(),
                            )
                            .await?
                    }
                }
            } else {
                first_2
            }
        })
    })
}

/// `email.header:_Accumulator.part_count`
fn accumulator_part_count(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([world.class_value("email.header:_Accumulator"), this.clone()]),
                )
                .await?,
                "__len__",
                Args::default(),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!("email.header:decode_header", decode_header),
    code!("email.header:Header.__init__", header_init),
    code!("email.header:Header.__str__", header_str),
    code!("email.header:Header.__eq__", header_eq),
    code!("email.header:Header.append", header_append),
    code!("email.header:Header._nonctext", header_nonctext),
    code!("email.header:Header.encode", header_encode),
    code!("email.header:Header._normalize", header_normalize),
    code!(
        "email.header:_ValueFormatter.__init__",
        value_formatter_init
    ),
    code!("email.header:_ValueFormatter._str", value_formatter_str),
    code!(
        "email.header:_ValueFormatter.__str__",
        value_formatter_str_2
    ),
    code!(
        "email.header:_ValueFormatter.newline",
        value_formatter_newline
    ),
    code!(
        "email.header:_ValueFormatter.add_transition",
        value_formatter_add_transition
    ),
    code!("email.header:_ValueFormatter.feed", value_formatter_feed),
    code!(
        "email.header:_ValueFormatter._maxlengths",
        value_formatter_maxlengths
    ),
    code!(
        "email.header:_ValueFormatter._ascii_split",
        value_formatter_ascii_split
    ),
    code!(
        "email.header:_ValueFormatter._append_chunk",
        value_formatter_append_chunk
    ),
    code!("email.header:_Accumulator.__init__", accumulator_init),
    code!("email.header:_Accumulator.push", accumulator_push),
    code!("email.header:_Accumulator.pop_from", accumulator_pop_from),
    code!("email.header:_Accumulator.pop", accumulator_pop),
    code!("email.header:_Accumulator.__len__", accumulator_len),
    code!("email.header:_Accumulator.__str__", accumulator_str),
    code!("email.header:_Accumulator.reset", accumulator_reset),
    code!("email.header:_Accumulator.is_onlyws", accumulator_is_onlyws),
    code!(
        "email.header:_Accumulator.part_count",
        accumulator_part_count
    ),
];
