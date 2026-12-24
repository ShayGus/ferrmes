//! `ruamel.yaml.reader` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `ruamel.yaml.reader:ReaderError.__init__`
fn reader_error_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let position = locals.take("position");
        let character = locals.take("character");
        let encoding = locals.take("encoding");
        let reason = locals.take("reason");
        world.set(&this, "name", name.clone()).await?;
        world.set(&this, "character", character.clone()).await?;
        world.set(&this, "position", position.clone()).await?;
        world.set(&this, "encoding", encoding.clone()).await?;
        world.set(&this, "reason", reason.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.reader:ReaderError.__str__`
fn reader_error_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_instance(
                &world.get(&this, "character").await?,
                &world.name("builtins:bytes")?,
            )
            .await?
        {
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str("'");
                shown_1 += &shown(world, &world.get(&this, "encoding").await?, 's', "").await?;
                shown_1.push_str("' codec can't decode byte #x");
                shown_1 += &shown(
                    world,
                    &call(
                        world,
                        "builtins:ord",
                        Args::new([world.get(&this, "character").await?]),
                    )
                    .await?,
                    ' ',
                    "02x",
                )
                .await?;
                shown_1.push_str(": ");
                shown_1 += &shown(world, &world.get(&this, "reason").await?, 's', "").await?;
                shown_1.push_str("\n  in \"");
                shown_1 += &shown(world, &world.get(&this, "name").await?, 's', "").await?;
                shown_1.push_str("\", position ");
                shown_1 += &shown(world, &world.get(&this, "position").await?, ' ', "d").await?;
                Val::from(shown_1)
            });
        } else {
            return Ok({
                let mut shown_2 = String::new();
                shown_2.push_str("unacceptable character #x");
                shown_2 += &shown(world, &world.get(&this, "character").await?, ' ', "04x").await?;
                shown_2.push_str(": ");
                shown_2 += &shown(world, &world.get(&this, "reason").await?, 's', "").await?;
                shown_2.push_str("\n  in \"");
                shown_2 += &shown(world, &world.get(&this, "name").await?, 's', "").await?;
                shown_2.push_str("\", position ");
                shown_2 += &shown(world, &world.get(&this, "position").await?, ' ', "d").await?;
                Val::from(shown_2)
            });
        }
    })
}

/// `ruamel.yaml.reader:Reader.__init__`
fn reader_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let stream = locals.take("stream");
        let loader = locals.take("loader");
        world.set(&this, "loader", loader.clone()).await?;
        if (!world.get(&this, "loader").await?.is_none())
            && (call(
                world,
                "builtins:getattr",
                Args::new([
                    world.get(&this, "loader").await?,
                    text("_reader"),
                    Val::None,
                ]),
            )
            .await?
            .is_none())
        {
            let new_1 = this.clone();
            world
                .set(&world.get(&this, "loader").await?, "_reader", new_1)
                .await?;
        }
        world.call(&this, "reset_reader", Args::default()).await?;
        world.set(&this, "stream", stream.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.reader:Reader.reset_reader`
fn reader_reset_reader(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.set(&this, "name", Val::None).await?;
        world.set(&this, "stream_pointer", Val::Int(0)).await?;
        world.set(&this, "eof", Val::Bool(true)).await?;
        world.set(&this, "buffer", text("")).await?;
        world.set(&this, "pointer", Val::Int(0)).await?;
        world.set(&this, "raw_buffer", Val::None).await?;
        world.set(&this, "raw_decode", Val::None).await?;
        world.set(&this, "encoding", Val::None).await?;
        world.set(&this, "index", Val::Int(0)).await?;
        world.set(&this, "line", Val::Int(0)).await?;
        world.set(&this, "column", Val::Int(0)).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.reader:Reader.stream`
fn reader_stream(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut done_1 = block(async {
            return Ok(Flow::Return(world.get(&this, "_stream").await?));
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
                            "ruamel.yaml.reader:YAMLStreamError",
                            Args::new([text("input stream needs to be specified")]),
                        )
                        .await?,
                    )
                    .await);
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

/// `ruamel.yaml.reader:Reader.stream.setter`
fn reader_stream_setter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let val = locals.take("val");
        if val.is_none() {
            return Ok(Val::None);
        }
        world.set(&this, "_stream", Val::None).await?;
        if world
            .is_instance(&val, &world.name("builtins:str")?)
            .await?
        {
            world.set(&this, "name", text("<unicode string>")).await?;
            world
                .call(&this, "check_printable", Args::new([val.clone()]))
                .await?;
            world
                .set(
                    &this,
                    "buffer",
                    op(world, Op::Add, &val, &text("\u{0}")).await?,
                )
                .await?;
        } else if world
            .is_instance(&val, &world.name("builtins:bytes")?)
            .await?
        {
            world.set(&this, "name", text("<byte string>")).await?;
            world.set(&this, "raw_buffer", val.clone()).await?;
            world
                .call(&this, "determine_encoding", Args::default())
                .await?;
        } else {
            if !(world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([val.clone(), text("read")]),
                    )
                    .await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "ruamel.yaml.reader:YAMLStreamError",
                        Args::new([text("stream argument needs to have a read() method")]),
                    )
                    .await?,
                )
                .await);
            }
            world.set(&this, "_stream", val.clone()).await?;
            world
                .set(
                    &this,
                    "name",
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            world.get(&this, "stream").await?,
                            text("name"),
                            text("<file>"),
                        ]),
                    )
                    .await?,
                )
                .await?;
            world.set(&this, "eof", Val::Bool(false)).await?;
            world.set(&this, "raw_buffer", Val::None).await?;
            world
                .call(&this, "determine_encoding", Args::default())
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.reader:Reader.peek`
fn reader_peek(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let index = locals.take("index");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                item(
                    world,
                    &world.get(&this, "buffer").await?,
                    &op(world, Op::Add, &world.get(&this, "pointer").await?, &index).await?,
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:IndexError")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &this,
                            "update",
                            Args::new([op(world, Op::Add, &index, &Val::Int(1)).await?]),
                        )
                        .await?;
                    return Ok(Flow::Return(
                        item(
                            world,
                            &world.get(&this, "buffer").await?,
                            &op(world, Op::Add, &world.get(&this, "pointer").await?, &index)
                                .await?,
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
        Ok(Val::None)
    })
}

/// `ruamel.yaml.reader:Reader.prefix`
fn reader_prefix(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let length = locals.take("length");
        if ordered(
            world,
            &op(world, Op::Add, &world.get(&this, "pointer").await?, &length).await?,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "buffer").await?]),
            )
            .await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            world
                .call(&this, "update", Args::new([length.clone()]))
                .await?;
        }
        item(
            world,
            &world.get(&this, "buffer").await?,
            &slice(
                world,
                world.get(&this, "pointer").await?,
                op(world, Op::Add, &world.get(&this, "pointer").await?, &length).await?,
                Val::None,
            )
            .await?,
        )
        .await
    })
}

/// `ruamel.yaml.reader:Reader.forward_1_1`
fn reader_forward_1_1(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut length = locals.take("length");
        if ordered(
            world,
            &op(
                world,
                Op::Add,
                &op(world, Op::Add, &world.get(&this, "pointer").await?, &length).await?,
                &Val::Int(1),
            )
            .await?,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "buffer").await?]),
            )
            .await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            world
                .call(
                    &this,
                    "update",
                    Args::new([op(world, Op::Add, &length, &Val::Int(1)).await?]),
                )
                .await?;
        }
        while !equal(world, &length, &Val::Int(0)).await? {
            let ch = item(
                world,
                &world.get(&this, "buffer").await?,
                &world.get(&this, "pointer").await?,
            )
            .await?;
            let own_1 = this.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_1, "pointer").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_1, "pointer", new).await?;
            let own_2 = this.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_2, "index").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_2, "index", new).await?;
            if (contains(world, &text("\n\u{85}\u{2028}\u{2029}"), &ch).await?)
                || ((equal(world, &ch, &text("\r")).await?)
                    && (!equal(
                        world,
                        &item(
                            world,
                            &world.get(&this, "buffer").await?,
                            &world.get(&this, "pointer").await?,
                        )
                        .await?,
                        &text("\n"),
                    )
                    .await?))
            {
                let own_3 = this.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_3, "line").await?,
                    &Val::Int(1),
                )
                .await?;
                world.set(&own_3, "line", new).await?;
                world.set(&this, "column", Val::Int(0)).await?;
            } else if !equal(world, &ch, &text("\u{feff}")).await? {
                let own_4 = this.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_4, "column").await?,
                    &Val::Int(1),
                )
                .await?;
                world.set(&own_4, "column", new).await?;
            }
            length = change(world, Op::Sub, &length, &Val::Int(1)).await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.reader:Reader.forward`
fn reader_forward(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut length = locals.take("length");
        if ordered(
            world,
            &op(
                world,
                Op::Add,
                &op(world, Op::Add, &world.get(&this, "pointer").await?, &length).await?,
                &Val::Int(1),
            )
            .await?,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "buffer").await?]),
            )
            .await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            world
                .call(
                    &this,
                    "update",
                    Args::new([op(world, Op::Add, &length, &Val::Int(1)).await?]),
                )
                .await?;
        }
        while !equal(world, &length, &Val::Int(0)).await? {
            let ch = item(
                world,
                &world.get(&this, "buffer").await?,
                &world.get(&this, "pointer").await?,
            )
            .await?;
            let own_1 = this.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_1, "pointer").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_1, "pointer", new).await?;
            let own_2 = this.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_2, "index").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_2, "index", new).await?;
            if (equal(world, &ch, &text("\n")).await?)
                || ((equal(world, &ch, &text("\r")).await?)
                    && (!equal(
                        world,
                        &item(
                            world,
                            &world.get(&this, "buffer").await?,
                            &world.get(&this, "pointer").await?,
                        )
                        .await?,
                        &text("\n"),
                    )
                    .await?))
            {
                let own_3 = this.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_3, "line").await?,
                    &Val::Int(1),
                )
                .await?;
                world.set(&own_3, "line", new).await?;
                world.set(&this, "column", Val::Int(0)).await?;
            } else if !equal(world, &ch, &text("\u{feff}")).await? {
                let own_4 = this.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_4, "column").await?,
                    &Val::Int(1),
                )
                .await?;
                world.set(&own_4, "column", new).await?;
            }
            length = change(world, Op::Sub, &length, &Val::Int(1)).await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.reader:Reader.get_mark`
fn reader_get_mark(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.get(&this, "stream").await?.is_none() {
            return call(
                world,
                "ruamel.yaml.reader:StringMark",
                Args::new([
                    world.get(&this, "name").await?,
                    world.get(&this, "index").await?,
                    world.get(&this, "line").await?,
                    world.get(&this, "column").await?,
                    world.get(&this, "buffer").await?,
                    world.get(&this, "pointer").await?,
                ]),
            )
            .await;
        } else {
            return call(
                world,
                "ruamel.yaml.reader:FileMark",
                Args::new([
                    world.get(&this, "name").await?,
                    world.get(&this, "index").await?,
                    world.get(&this, "line").await?,
                    world.get(&this, "column").await?,
                ]),
            )
            .await;
        }
    })
}

/// `ruamel.yaml.reader:Reader.determine_encoding`
fn reader_determine_encoding(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        while !(world.is_true(&world.get(&this, "eof").await?).await?)
            && ((world.get(&this, "raw_buffer").await?.is_none())
                || (ordered(
                    world,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([world.get(&this, "raw_buffer").await?]),
                    )
                    .await?,
                    &Val::Int(2),
                    std::cmp::Ordering::is_lt,
                )
                .await?))
        {
            world.call(&this, "update_raw", Args::default()).await?;
        }
        if world
            .is_instance(
                &world.get(&this, "raw_buffer").await?,
                &world.name("builtins:bytes")?,
            )
            .await?
        {
            if world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "raw_buffer").await?,
                            "startswith",
                            Args::new([world.look_up("codecs:BOM_UTF16_LE").await?]),
                        )
                        .await?,
                )
                .await?
            {
                world
                    .set(
                        &this,
                        "raw_decode",
                        world.look_up("codecs:utf_16_le_decode").await?,
                    )
                    .await?;
                world.set(&this, "encoding", text("utf-16-le")).await?;
            } else if world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "raw_buffer").await?,
                            "startswith",
                            Args::new([world.look_up("codecs:BOM_UTF16_BE").await?]),
                        )
                        .await?,
                )
                .await?
            {
                world
                    .set(
                        &this,
                        "raw_decode",
                        world.look_up("codecs:utf_16_be_decode").await?,
                    )
                    .await?;
                world.set(&this, "encoding", text("utf-16-be")).await?;
            } else {
                world
                    .set(
                        &this,
                        "raw_decode",
                        world.look_up("codecs:utf_8_decode").await?,
                    )
                    .await?;
                world.set(&this, "encoding", text("utf-8")).await?;
            }
        }
        world
            .call(&this, "update", Args::new([Val::Int(1)]))
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.reader:Reader._get_non_printable_ascii`
fn reader_get_non_printable_ascii(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let data = locals.take("data");
        let ascii_bytes = world
            .call(&data, "encode", Args::new([text("ascii")]))
            .await?;
        let non_printables = world
            .call(
                &ascii_bytes,
                "translate",
                Args::new([Val::None, world.get(&cls, "_printable_ascii").await?]),
            )
            .await?;
        if !world.is_true(&non_printables).await? {
            return Ok(Val::None);
        }
        let non_printable = item(
            world,
            &non_printables,
            &slice(world, Val::None, Val::Int(1), Val::None).await?,
        )
        .await?;
        Ok(Val::tuple([
            world
                .call(&ascii_bytes, "index", Args::new([non_printable.clone()]))
                .await?,
            world
                .call(&non_printable, "decode", Args::new([text("ascii")]))
                .await?,
        ]))
    })
}

/// `ruamel.yaml.reader:Reader._get_non_printable_regex`
fn reader_get_non_printable_regex(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let data = locals.take("data");
        let match_ = world
            .call(
                &world.get(&cls, "NON_PRINTABLE").await?,
                "search",
                Args::new([data.clone()]),
            )
            .await?;
        if !(world
            .is_true(&call(world, "builtins:bool", Args::new([match_.clone()])).await?)
            .await?)
        {
            return Ok(Val::None);
        }
        Ok(Val::tuple([
            world.call(&match_, "start", Args::default()).await?,
            world.call(&match_, "group", Args::default()).await?,
        ]))
    })
}

/// `ruamel.yaml.reader:Reader._get_non_printable`
fn reader_get_non_printable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let data = locals.take("data");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&cls, "_get_non_printable_ascii", Args::new([data.clone()]))
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:UnicodeEncodeError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        world
                            .call(&cls, "_get_non_printable_regex", Args::new([data.clone()]))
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
        Ok(Val::None)
    })
}

/// `ruamel.yaml.reader:Reader.check_printable`
fn reader_check_printable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        let non_printable_match = world
            .call(&this, "_get_non_printable", Args::new([data.clone()]))
            .await?;
        if !non_printable_match.is_none() {
            let [part_1, part_2] = unpack(world, &non_printable_match).await?;
            let start = part_1;
            let character = part_2;
            let position = op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Add,
                    &world.get(&this, "index").await?,
                    &op(
                        world,
                        Op::Sub,
                        &call(
                            world,
                            "builtins:len",
                            Args::new([world.get(&this, "buffer").await?]),
                        )
                        .await?,
                        &world.get(&this, "pointer").await?,
                    )
                    .await?,
                )
                .await?,
                &start,
            )
            .await?;
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.reader:ReaderError",
                    Args::new([
                        world.get(&this, "name").await?,
                        position.clone(),
                        call(world, "builtins:ord", Args::new([character.clone()])).await?,
                        text("unicode"),
                        text("special characters are not allowed"),
                    ]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.reader:Reader.update`
fn reader_update(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let length = locals.take("length");
        if world.get(&this, "raw_buffer").await?.is_none() {
            return Ok(Val::None);
        }
        world
            .set(
                &this,
                "buffer",
                item(
                    world,
                    &world.get(&this, "buffer").await?,
                    &slice(
                        world,
                        world.get(&this, "pointer").await?,
                        Val::None,
                        Val::None,
                    )
                    .await?,
                )
                .await?,
            )
            .await?;
        world.set(&this, "pointer", Val::Int(0)).await?;
        let mut data = Val::None;
        let mut converted = Val::None;
        let mut exc = Val::None;
        let mut character = Val::None;
        let mut position = Val::None;
        while ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "buffer").await?]),
            )
            .await?,
            &length,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            if !(world.is_true(&world.get(&this, "eof").await?).await?) {
                world.call(&this, "update_raw", Args::default()).await?;
            }
            if !world.get(&this, "raw_decode").await?.is_none() {
                let mut done_1 = block(async {
                    let [part_2, part_3] = unpack(
                        world,
                        &world
                            .call(
                                &this,
                                "raw_decode",
                                Args::new([
                                    world.get(&this, "raw_buffer").await?,
                                    text("strict"),
                                    world.get(&this, "eof").await?,
                                ]),
                            )
                            .await?,
                    )
                    .await?;
                    data = part_2;
                    converted = part_3;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_4) = &done_1 {
                    let error_4 = error_4.clone();
                    if takes(world, &error_4, &world.name("builtins:UnicodeDecodeError")?).await? {
                        exc = Val::from(error_4.clone());
                        done_1 = block(async {
                            character = item(
                                world,
                                &world.get(&this, "raw_buffer").await?,
                                &world.get(&exc, "start").await?,
                            )
                            .await?;
                            if !world.get(&this, "stream").await?.is_none() {
                                position = op(
                                    world,
                                    Op::Add,
                                    &op(
                                        world,
                                        Op::Sub,
                                        &world.get(&this, "stream_pointer").await?,
                                        &call(
                                            world,
                                            "builtins:len",
                                            Args::new([world.get(&this, "raw_buffer").await?]),
                                        )
                                        .await?,
                                    )
                                    .await?,
                                    &world.get(&exc, "start").await?,
                                )
                                .await?;
                            } else if !world.get(&this, "stream").await?.is_none() {
                                position = op(
                                    world,
                                    Op::Add,
                                    &op(
                                        world,
                                        Op::Sub,
                                        &world.get(&this, "stream_pointer").await?,
                                        &call(
                                            world,
                                            "builtins:len",
                                            Args::new([world.get(&this, "raw_buffer").await?]),
                                        )
                                        .await?,
                                    )
                                    .await?,
                                    &world.get(&exc, "start").await?,
                                )
                                .await?;
                            } else {
                                position = world.get(&exc, "start").await?;
                            }
                            return Err(raised(
                                world,
                                &call(
                                    world,
                                    "ruamel.yaml.reader:ReaderError",
                                    Args::new([
                                        world.get(&this, "name").await?,
                                        position.clone(),
                                        character.clone(),
                                        world.get(&exc, "encoding").await?,
                                        world.get(&exc, "reason").await?,
                                    ]),
                                )
                                .await?,
                            )
                            .await);
                        })
                        .await;
                    }
                }
                done_1?;
            } else {
                data = world.get(&this, "raw_buffer").await?;
                converted = call(world, "builtins:len", Args::new([data.clone()])).await?;
            }
            world
                .call(&this, "check_printable", Args::new([data.clone()]))
                .await?;
            let own_5 = this.clone();
            let new = change(world, Op::Add, &world.get(&own_5, "buffer").await?, &data).await?;
            world.set(&own_5, "buffer", new).await?;
            world
                .set(
                    &this,
                    "raw_buffer",
                    item(
                        world,
                        &world.get(&this, "raw_buffer").await?,
                        &slice(world, converted.clone(), Val::None, Val::None).await?,
                    )
                    .await?,
                )
                .await?;
            if world.is_true(&world.get(&this, "eof").await?).await? {
                let own_6 = this.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_6, "buffer").await?,
                    &text("\u{0}"),
                )
                .await?;
                world.set(&own_6, "buffer", new).await?;
                world.set(&this, "raw_buffer", Val::None).await?;
                break;
            }
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.reader:Reader.update_raw`
fn reader_update_raw(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut size = locals.take("size");
        if size.is_none() {
            size = Val::Int(4096);
        }
        let data = world
            .call(
                &world.get(&this, "stream").await?,
                "read",
                Args::new([size.clone()]),
            )
            .await?;
        if world.get(&this, "raw_buffer").await?.is_none() {
            world.set(&this, "raw_buffer", data.clone()).await?;
        } else {
            let own_1 = this.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_1, "raw_buffer").await?,
                &data,
            )
            .await?;
            world.set(&own_1, "raw_buffer", new).await?;
        }
        let own_2 = this.clone();
        let new = change(
            world,
            Op::Add,
            &world.get(&own_2, "stream_pointer").await?,
            &call(world, "builtins:len", Args::new([data.clone()])).await?,
        )
        .await?;
        world.set(&own_2, "stream_pointer", new).await?;
        if !world.is_true(&data).await? {
            world.set(&this, "eof", Val::Bool(true)).await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("ruamel.yaml.reader:ReaderError.__init__", reader_error_init),
    code!("ruamel.yaml.reader:ReaderError.__str__", reader_error_str),
    code!("ruamel.yaml.reader:Reader.__init__", reader_init),
    code!(
        "ruamel.yaml.reader:Reader.reset_reader",
        reader_reset_reader
    ),
    code!("ruamel.yaml.reader:Reader.stream", reader_stream),
    code!(
        "ruamel.yaml.reader:Reader.stream.setter",
        reader_stream_setter
    ),
    code!("ruamel.yaml.reader:Reader.peek", reader_peek),
    code!("ruamel.yaml.reader:Reader.prefix", reader_prefix),
    code!("ruamel.yaml.reader:Reader.forward_1_1", reader_forward_1_1),
    code!("ruamel.yaml.reader:Reader.forward", reader_forward),
    code!("ruamel.yaml.reader:Reader.get_mark", reader_get_mark),
    code!(
        "ruamel.yaml.reader:Reader.determine_encoding",
        reader_determine_encoding
    ),
    code!(
        "ruamel.yaml.reader:Reader._get_non_printable_ascii",
        reader_get_non_printable_ascii
    ),
    code!(
        "ruamel.yaml.reader:Reader._get_non_printable_regex",
        reader_get_non_printable_regex
    ),
    code!(
        "ruamel.yaml.reader:Reader._get_non_printable",
        reader_get_non_printable
    ),
    code!(
        "ruamel.yaml.reader:Reader.check_printable",
        reader_check_printable
    ),
    code!("ruamel.yaml.reader:Reader.update", reader_update),
    code!("ruamel.yaml.reader:Reader.update_raw", reader_update_raw),
];
