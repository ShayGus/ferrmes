//! `email.charset` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `email.charset:_encode`
fn encode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let string = locals.take("string");
        let codec = locals.take("codec");
        if equal(
            world,
            &codec,
            &world.look_up("email.charset:UNKNOWN8BIT").await?,
        )
        .await?
        {
            return world
                .call(
                    &string,
                    "encode",
                    Args::new([text("ascii"), text("surrogateescape")]),
                )
                .await;
        } else {
            return world
                .call(&string, "encode", Args::new([codec.clone()]))
                .await;
        }
    })
}

/// `email.charset:Charset.__init__`
fn charset_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut input_charset = locals.take("input_charset");
        let mut done_1 = block(async {
            if world
                .is_instance(&input_charset, &world.name("builtins:str")?)
                .await?
            {
                world
                    .call(&input_charset, "encode", Args::new([text("ascii")]))
                    .await?;
            } else {
                input_charset = call(
                    world,
                    "builtins:str",
                    Args::new([input_charset.clone(), text("ascii")]),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:UnicodeError")?).await? {
                done_1 = block(async {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "email.errors:CharsetError",
                            Args::new([input_charset.clone()]),
                        )
                        .await?,
                    )
                    .await);
                })
                .await;
            }
        }
        done_1?;
        input_charset = world.call(&input_charset, "lower", Args::default()).await?;
        world
            .set(
                &this,
                "input_charset",
                world
                    .call(
                        &world.look_up("email.charset:ALIASES").await?,
                        "get",
                        Args::new([input_charset.clone(), input_charset.clone()]),
                    )
                    .await?,
            )
            .await?;
        let [part_3, part_4, part_5] = unpack(
            world,
            &world
                .call(
                    &world.look_up("email.charset:CHARSETS").await?,
                    "get",
                    Args::new([
                        world.get(&this, "input_charset").await?,
                        Val::tuple([
                            world.look_up("email.charset:SHORTEST").await?,
                            world.look_up("email.charset:BASE64").await?,
                            Val::None,
                        ]),
                    ]),
                )
                .await?,
        )
        .await?;
        let henc = part_3;
        let benc = part_4;
        let mut conv = part_5;
        if !world.is_true(&conv).await? {
            conv = world.get(&this, "input_charset").await?;
        }
        world.set(&this, "header_encoding", henc.clone()).await?;
        world.set(&this, "body_encoding", benc.clone()).await?;
        world
            .set(
                &this,
                "output_charset",
                world
                    .call(
                        &world.look_up("email.charset:ALIASES").await?,
                        "get",
                        Args::new([conv.clone(), conv.clone()]),
                    )
                    .await?,
            )
            .await?;
        world
            .set(
                &this,
                "input_codec",
                world
                    .call(
                        &world.look_up("email.charset:CODEC_MAP").await?,
                        "get",
                        Args::new([
                            world.get(&this, "input_charset").await?,
                            world.get(&this, "input_charset").await?,
                        ]),
                    )
                    .await?,
            )
            .await?;
        world
            .set(
                &this,
                "output_codec",
                world
                    .call(
                        &world.look_up("email.charset:CODEC_MAP").await?,
                        "get",
                        Args::new([
                            world.get(&this, "output_charset").await?,
                            world.get(&this, "output_charset").await?,
                        ]),
                    )
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `email.charset:Charset.__repr__`
fn charset_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.get(&this, "input_charset").await?,
                "lower",
                Args::default(),
            )
            .await
    })
}

/// `email.charset:Charset.__eq__`
fn charset_eq(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let other = locals.take("other");
        Ok(Val::Bool(
            equal(
                world,
                &call(world, "builtins:str", Args::new([this.clone()])).await?,
                &world
                    .call(
                        &call(world, "builtins:str", Args::new([other.clone()])).await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
            )
            .await?,
        ))
    })
}

/// `email.charset:Charset.get_body_encoding`
fn charset_get_body_encoding(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(!equal(
            world,
            &world.get(&this, "body_encoding").await?,
            &world.look_up("email.charset:SHORTEST").await?,
        )
        .await?)
        {
            return Err(raised(
                world,
                &call(world, "builtins:AssertionError", Args::default()).await?,
            )
            .await);
        }
        if equal(
            world,
            &world.get(&this, "body_encoding").await?,
            &world.look_up("email.charset:QP").await?,
        )
        .await?
        {
            return Ok(text("quoted-printable"));
        } else if equal(
            world,
            &world.get(&this, "body_encoding").await?,
            &world.look_up("email.charset:BASE64").await?,
        )
        .await?
        {
            return Ok(text("base64"));
        } else {
            return world.look_up("email.charset:encode_7or8bit").await;
        }
    })
}

/// `email.charset:Charset.get_output_charset`
fn charset_get_output_charset(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let first_1 = world.get(&this, "output_charset").await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world.get(&this, "input_charset").await?
            }
        })
    })
}

/// `email.charset:Charset.header_encode`
fn charset_header_encode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let string = locals.take("string");
        let codec = {
            let first_1 = world.get(&this, "output_codec").await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("us-ascii")
            }
        };
        let header_bytes = call(
            world,
            "email.charset:_encode",
            Args::new([string.clone(), codec.clone()]),
        )
        .await?;
        let encoder_module = world
            .call(&this, "_get_encoder", Args::new([header_bytes.clone()]))
            .await?;
        if encoder_module.is_none() {
            return Ok(string.clone());
        }
        world
            .call(
                &encoder_module,
                "header_encode",
                Args::new([header_bytes.clone(), codec.clone()]),
            )
            .await
    })
}

/// `email.charset:Charset.header_encode_lines`
fn charset_header_encode_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let string = locals.take("string");
        let maxlengths = locals.take("maxlengths");
        let codec = {
            let first_1 = world.get(&this, "output_codec").await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("us-ascii")
            }
        };
        let mut header_bytes = call(
            world,
            "email.charset:_encode",
            Args::new([string.clone(), codec.clone()]),
        )
        .await?;
        let encoder_module = world
            .call(&this, "_get_encoder", Args::new([header_bytes.clone()]))
            .await?;
        let encoder = call(
            world,
            "email.charset:partial",
            Args::new([world.get(&encoder_module, "header_encode").await?])
                .with("charset", codec.clone()),
        )
        .await?;
        let charset = world
            .call(&this, "get_output_charset", Args::default())
            .await?;
        let extra = op(
            world,
            Op::Add,
            &call(world, "builtins:len", Args::new([charset.clone()])).await?,
            &world.look_up("email.charset:RFC2047_CHROME_LEN").await?,
        )
        .await?;
        let lines = list(vec![]);
        let mut current_line = list(vec![]);
        let mut maxlen = op(
            world,
            Op::Sub,
            &call(world, "builtins:next", Args::new([maxlengths.clone()])).await?,
            &extra,
        )
        .await?;
        let mut joined_line = Val::None;
        let mut each_2 = Each::of(world, &string).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let character = thing_3;
            world
                .call(&current_line, "append", Args::new([character.clone()]))
                .await?;
            let this_line = world
                .call(
                    &world.look_up("email.charset:EMPTYSTRING").await?,
                    "join",
                    Args::new([current_line.clone()]),
                )
                .await?;
            let length = world
                .call(
                    &encoder_module,
                    "header_length",
                    Args::new([call(
                        world,
                        "email.charset:_encode",
                        Args::new([this_line.clone(), charset.clone()]),
                    )
                    .await?]),
                )
                .await?;
            if ordered(world, &length, &maxlen, std::cmp::Ordering::is_gt).await? {
                world.call(&current_line, "pop", Args::default()).await?;
                if !world.is_true(&lines).await? && !world.is_true(&current_line).await? {
                    world.call(&lines, "append", Args::new([Val::None])).await?;
                } else {
                    joined_line = world
                        .call(
                            &world.look_up("email.charset:EMPTYSTRING").await?,
                            "join",
                            Args::new([current_line.clone()]),
                        )
                        .await?;
                    header_bytes = call(
                        world,
                        "email.charset:_encode",
                        Args::new([joined_line.clone(), codec.clone()]),
                    )
                    .await?;
                    world
                        .call(
                            &lines,
                            "append",
                            Args::new([world
                                .call(&encoder, "__call__", Args::new([header_bytes.clone()]))
                                .await?]),
                        )
                        .await?;
                }
                current_line = list(vec![character.clone()]);
                maxlen = op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:next", Args::new([maxlengths.clone()])).await?,
                    &extra,
                )
                .await?;
            }
        }
        joined_line = world
            .call(
                &world.look_up("email.charset:EMPTYSTRING").await?,
                "join",
                Args::new([current_line.clone()]),
            )
            .await?;
        header_bytes = call(
            world,
            "email.charset:_encode",
            Args::new([joined_line.clone(), codec.clone()]),
        )
        .await?;
        world
            .call(
                &lines,
                "append",
                Args::new([world
                    .call(&encoder, "__call__", Args::new([header_bytes.clone()]))
                    .await?]),
            )
            .await?;
        Ok(lines.clone())
    })
}

/// `email.charset:Charset._get_encoder`
fn charset_get_encoder(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let header_bytes = locals.take("header_bytes");
        if equal(
            world,
            &world.get(&this, "header_encoding").await?,
            &world.look_up("email.charset:BASE64").await?,
        )
        .await?
        {
            return world.look_up("email.base64mime").await;
        } else if equal(
            world,
            &world.get(&this, "header_encoding").await?,
            &world.look_up("email.charset:QP").await?,
        )
        .await?
        {
            return world.look_up("email.quoprimime").await;
        } else if equal(
            world,
            &world.get(&this, "header_encoding").await?,
            &world.look_up("email.charset:SHORTEST").await?,
        )
        .await?
        {
            let len64 = call(
                world,
                "email.base64mime:header_length",
                Args::new([header_bytes.clone()]),
            )
            .await?;
            let lenqp = call(
                world,
                "email.quoprimime:header_length",
                Args::new([header_bytes.clone()]),
            )
            .await?;
            if ordered(world, &len64, &lenqp, std::cmp::Ordering::is_lt).await? {
                return world.look_up("email.base64mime").await;
            } else {
                return world.look_up("email.quoprimime").await;
            }
        } else {
            return Ok(Val::None);
        }
    })
}

/// `email.charset:Charset.body_encode`
fn charset_body_encode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut string = locals.take("string");
        if !world.is_true(&string).await? {
            return Ok(string.clone());
        }
        if is_same(
            &world.get(&this, "body_encoding").await?,
            &world.look_up("email.charset:BASE64").await?,
        ) {
            if world
                .is_instance(&string, &world.name("builtins:str")?)
                .await?
            {
                string = world
                    .call(
                        &string,
                        "encode",
                        Args::new([world.get(&this, "output_charset").await?]),
                    )
                    .await?;
            }
            return call(
                world,
                "email.base64mime:body_encode",
                Args::new([string.clone()]),
            )
            .await;
        } else if is_same(
            &world.get(&this, "body_encoding").await?,
            &world.look_up("email.charset:QP").await?,
        ) {
            if world
                .is_instance(&string, &world.name("builtins:str")?)
                .await?
            {
                string = world
                    .call(
                        &string,
                        "encode",
                        Args::new([world.get(&this, "output_charset").await?]),
                    )
                    .await?;
            }
            string = world
                .call(&string, "decode", Args::new([text("latin1")]))
                .await?;
            return call(
                world,
                "email.quoprimime:body_encode",
                Args::new([string.clone()]),
            )
            .await;
        } else {
            if world
                .is_instance(&string, &world.name("builtins:str")?)
                .await?
            {
                string = world
                    .call(
                        &world
                            .call(
                                &string,
                                "encode",
                                Args::new([world.get(&this, "output_charset").await?]),
                            )
                            .await?,
                        "decode",
                        Args::new([text("ascii")]),
                    )
                    .await?;
            }
            return Ok(string.clone());
        }
    })
}

pub(super) static NAMES: Names = &[
    code!("email.charset:_encode", encode),
    code!("email.charset:Charset.__init__", charset_init),
    code!("email.charset:Charset.__repr__", charset_repr),
    code!("email.charset:Charset.__eq__", charset_eq),
    code!(
        "email.charset:Charset.get_body_encoding",
        charset_get_body_encoding
    ),
    code!(
        "email.charset:Charset.get_output_charset",
        charset_get_output_charset
    ),
    code!("email.charset:Charset.header_encode", charset_header_encode),
    code!(
        "email.charset:Charset.header_encode_lines",
        charset_header_encode_lines
    ),
    code!("email.charset:Charset._get_encoder", charset_get_encoder),
    code!("email.charset:Charset.body_encode", charset_body_encode),
];
