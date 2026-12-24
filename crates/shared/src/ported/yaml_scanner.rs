//! `ruamel.yaml.scanner` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `ruamel.yaml.scanner:xprintf`
fn xprintf(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let kw = locals.take("kw");
        call(
            world,
            "ruamel.yaml.scanner:nprintf",
            Args::default()
                .all(&args_, world)
                .await?
                .all_named(&kw, world)
                .await?,
        )
        .await
    })
}

/// `ruamel.yaml.scanner:SimpleKey.__init__`
fn simple_key_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let token_number = locals.take("token_number");
        let required = locals.take("required");
        let index = locals.take("index");
        let line = locals.take("line");
        let column = locals.take("column");
        let mark = locals.take("mark");
        world
            .set(&this, "token_number", token_number.clone())
            .await?;
        world.set(&this, "required", required.clone()).await?;
        world.set(&this, "index", index.clone()).await?;
        world.set(&this, "line", line.clone()).await?;
        world.set(&this, "column", column.clone()).await?;
        world.set(&this, "mark", mark.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.__init__`
fn scanner_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let loader = locals.take("loader");
        world.set(&this, "loader", loader.clone()).await?;
        if (!world.get(&this, "loader").await?.is_none())
            && (call(
                world,
                "builtins:getattr",
                Args::new([
                    world.get(&this, "loader").await?,
                    text("_scanner"),
                    Val::None,
                ]),
            )
            .await?
            .is_none())
        {
            let new_1 = this.clone();
            world
                .set(&world.get(&this, "loader").await?, "_scanner", new_1)
                .await?;
        }
        world.call(&this, "reset_scanner", Args::default()).await?;
        world.set(&this, "first_time", Val::Bool(false)).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.flow_level`
fn scanner_flow_level(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:len",
            Args::new([world.get(&this, "flow_context").await?]),
        )
        .await
    })
}

/// `ruamel.yaml.scanner:Scanner.reset_scanner`
fn scanner_reset_scanner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.set(&this, "done", Val::Bool(false)).await?;
        world.set(&this, "flow_context", list(vec![])).await?;
        world.set(&this, "tokens", list(vec![])).await?;
        world
            .call(&this, "fetch_stream_start", Args::default())
            .await?;
        world.set(&this, "tokens_taken", Val::Int(0)).await?;
        world.set(&this, "indent", Val::Int(-1)).await?;
        world.set(&this, "indents", list(vec![])).await?;
        world
            .set(&this, "allow_simple_key", Val::Bool(true))
            .await?;
        world
            .set(&this, "possible_simple_keys", NewDict::default().done())
            .await?;
        world.set(&this, "yaml_version", Val::None).await?;
        world.set(&this, "tag_directives", list(vec![])).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.reader`
fn scanner_reader(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut done_1 = block(async {
            return Ok(Flow::Return(world.get(&this, "_scanner_reader").await?));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async {
                    if world
                        .is_true(
                            &call(
                                world,
                                "builtins:hasattr",
                                Args::new([world.get(&this, "loader").await?, text("typ")]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        world
                            .set(
                                &this,
                                "_scanner_reader",
                                world.get(&this, "loader.reader").await?,
                            )
                            .await?;
                    } else {
                        world
                            .set(
                                &this,
                                "_scanner_reader",
                                world.get(&this, "loader._reader").await?,
                            )
                            .await?;
                    }
                    return Ok(Flow::Return(world.get(&this, "_scanner_reader").await?));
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

/// `ruamel.yaml.scanner:Scanner.scanner_processing_version`
fn scanner_scanner_processing_version(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([world.get(&this, "loader").await?, text("typ")]),
                )
                .await?,
            )
            .await?
        {
            return world.get(&this, "loader.resolver.processing_version").await;
        }
        world.get(&this, "loader.processing_version").await
    })
}

/// `ruamel.yaml.scanner:Scanner.check_token`
fn scanner_check_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let choices = locals.take("choices");
        while world
            .is_true(
                &world
                    .call(&this, "need_more_tokens", Args::default())
                    .await?,
            )
            .await?
        {
            world
                .call(&this, "fetch_more_tokens", Args::default())
                .await?;
        }
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "tokens").await?]),
            )
            .await?,
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            if !world.is_true(&choices).await? {
                return Ok(Val::Bool(true));
            }
            let mut each_1 = Each::of(world, &choices).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let choice = thing_2;
                if world
                    .is_instance(
                        &item(world, &world.get(&this, "tokens").await?, &Val::Int(0)).await?,
                        &choice,
                    )
                    .await?
                {
                    return Ok(Val::Bool(true));
                }
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `ruamel.yaml.scanner:Scanner.peek_token`
fn scanner_peek_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        while world
            .is_true(
                &world
                    .call(&this, "need_more_tokens", Args::default())
                    .await?,
            )
            .await?
        {
            world
                .call(&this, "fetch_more_tokens", Args::default())
                .await?;
        }
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "tokens").await?]),
            )
            .await?,
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return item(world, &world.get(&this, "tokens").await?, &Val::Int(0)).await;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.get_token`
fn scanner_get_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        while world
            .is_true(
                &world
                    .call(&this, "need_more_tokens", Args::default())
                    .await?,
            )
            .await?
        {
            world
                .call(&this, "fetch_more_tokens", Args::default())
                .await?;
        }
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "tokens").await?]),
            )
            .await?,
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            let own_1 = this.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_1, "tokens_taken").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_1, "tokens_taken", new).await?;
            return world
                .call(
                    &world.get(&this, "tokens").await?,
                    "pop",
                    Args::new([Val::Int(0)]),
                )
                .await;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.need_more_tokens`
fn scanner_need_more_tokens(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.is_true(&world.get(&this, "done").await?).await? {
            return Ok(Val::Bool(false));
        }
        if equal(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "tokens").await?]),
            )
            .await?,
            &Val::Int(0),
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        world
            .call(&this, "stale_possible_simple_keys", Args::default())
            .await?;
        if equal(
            world,
            &world
                .call(&this, "next_possible_simple_key", Args::default())
                .await?,
            &world.get(&this, "tokens_taken").await?,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool(false))
    })
}

/// `ruamel.yaml.scanner:Scanner.fetch_comment`
fn scanner_fetch_comment(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        return Err(raised(world, &world.name("builtins:NotImplementedError")?).await);
    })
}

/// `ruamel.yaml.scanner:Scanner.fetch_more_tokens`
fn scanner_fetch_more_tokens(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let comment = world
            .call(&this, "scan_to_next_token", Args::default())
            .await?;
        if !comment.is_none() {
            return world
                .call(&this, "fetch_comment", Args::new([comment.clone()]))
                .await;
        }
        world
            .call(&this, "stale_possible_simple_keys", Args::default())
            .await?;
        world
            .call(
                &this,
                "unwind_indent",
                Args::new([world.get(&this, "reader.column").await?]),
            )
            .await?;
        let ch = world
            .call(&world.get(&this, "reader").await?, "peek", Args::default())
            .await?;
        if equal(world, &ch, &text("\u{0}")).await? {
            return world.call(&this, "fetch_stream_end", Args::default()).await;
        }
        if (equal(world, &ch, &text("%")).await?)
            && world
                .is_true(
                    &world
                        .call(&this, "check_directive", Args::default())
                        .await?,
                )
                .await?
        {
            return world.call(&this, "fetch_directive", Args::default()).await;
        }
        if (equal(world, &ch, &text("-")).await?)
            && world
                .is_true(
                    &world
                        .call(&this, "check_document_start", Args::default())
                        .await?,
                )
                .await?
        {
            return world
                .call(&this, "fetch_document_start", Args::default())
                .await;
        }
        if (equal(world, &ch, &text(".")).await?)
            && world
                .is_true(
                    &world
                        .call(&this, "check_document_end", Args::default())
                        .await?,
                )
                .await?
        {
            return world
                .call(&this, "fetch_document_end", Args::default())
                .await;
        }
        if equal(world, &ch, &text("[")).await? {
            return world
                .call(&this, "fetch_flow_sequence_start", Args::default())
                .await;
        }
        if equal(world, &ch, &text("{")).await? {
            return world
                .call(&this, "fetch_flow_mapping_start", Args::default())
                .await;
        }
        if equal(world, &ch, &text("]")).await? {
            return world
                .call(&this, "fetch_flow_sequence_end", Args::default())
                .await;
        }
        if equal(world, &ch, &text("}")).await? {
            return world
                .call(&this, "fetch_flow_mapping_end", Args::default())
                .await;
        }
        if equal(world, &ch, &text(",")).await? {
            return world.call(&this, "fetch_flow_entry", Args::default()).await;
        }
        if (equal(world, &ch, &text("-")).await?)
            && world
                .is_true(
                    &world
                        .call(&this, "check_block_entry", Args::default())
                        .await?,
                )
                .await?
        {
            return world
                .call(&this, "fetch_block_entry", Args::default())
                .await;
        }
        if (equal(world, &ch, &text("?")).await?)
            && world
                .is_true(&world.call(&this, "check_key", Args::default()).await?)
                .await?
        {
            return world.call(&this, "fetch_key", Args::default()).await;
        }
        if (equal(world, &ch, &text(":")).await?)
            && world
                .is_true(&world.call(&this, "check_value", Args::default()).await?)
                .await?
        {
            return world.call(&this, "fetch_value", Args::default()).await;
        }
        if equal(world, &ch, &text("*")).await? {
            return world.call(&this, "fetch_alias", Args::default()).await;
        }
        if equal(world, &ch, &text("&")).await? {
            return world.call(&this, "fetch_anchor", Args::default()).await;
        }
        if equal(world, &ch, &text("!")).await? {
            return world.call(&this, "fetch_tag", Args::default()).await;
        }
        if (equal(world, &ch, &text("|")).await?)
            && !(world
                .is_true(&world.get(&this, "flow_level").await?)
                .await?)
        {
            return world.call(&this, "fetch_literal", Args::default()).await;
        }
        if (equal(world, &ch, &text(">")).await?)
            && !(world
                .is_true(&world.get(&this, "flow_level").await?)
                .await?)
        {
            return world.call(&this, "fetch_folded", Args::default()).await;
        }
        if equal(world, &ch, &text("'")).await? {
            return world.call(&this, "fetch_single", Args::default()).await;
        }
        if equal(world, &ch, &text("\"")).await? {
            return world.call(&this, "fetch_double", Args::default()).await;
        }
        if world
            .is_true(&world.call(&this, "check_plain", Args::default()).await?)
            .await?
        {
            return world.call(&this, "fetch_plain", Args::default()).await;
        }
        return Err(raised(
            world,
            &call(
                world,
                "ruamel.yaml.scanner:ScannerError",
                Args::new([
                    text("while scanning for the next token"),
                    Val::None,
                    {
                        let mut shown_1 = String::new();
                        shown_1.push_str("found character ");
                        shown_1 += &shown(world, &ch, 'r', "").await?;
                        shown_1.push_str(" that cannot start any token");
                        Val::from(shown_1)
                    },
                    world
                        .call(
                            &world.get(&this, "reader").await?,
                            "get_mark",
                            Args::default(),
                        )
                        .await?,
                ]),
            )
            .await?,
        )
        .await);
    })
}

/// `ruamel.yaml.scanner:Scanner.next_possible_simple_key`
fn scanner_next_possible_simple_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut min_token_number = Val::None;
        let mut each_1 = Each::of(world, &world.get(&this, "possible_simple_keys").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let level = thing_2;
            let key = item(
                world,
                &world.get(&this, "possible_simple_keys").await?,
                &level,
            )
            .await?;
            if min_token_number.is_none()
                || (ordered(
                    world,
                    &world.get(&key, "token_number").await?,
                    &min_token_number,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
            {
                min_token_number = world.get(&key, "token_number").await?;
            }
        }
        Ok(min_token_number.clone())
    })
}

/// `ruamel.yaml.scanner:Scanner.stale_possible_simple_keys`
fn scanner_stale_possible_simple_keys(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:list",
                Args::new([world.get(&this, "possible_simple_keys").await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let level = thing_2;
            let key = item(
                world,
                &world.get(&this, "possible_simple_keys").await?,
                &level,
            )
            .await?;
            if (!equal(
                world,
                &world.get(&key, "line").await?,
                &world.get(&this, "reader.line").await?,
            )
            .await?)
                || (ordered(
                    world,
                    &op(
                        world,
                        Op::Sub,
                        &world.get(&this, "reader.index").await?,
                        &world.get(&key, "index").await?,
                    )
                    .await?,
                    &Val::Int(1024),
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                if world.is_true(&world.get(&key, "required").await?).await? {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "ruamel.yaml.scanner:ScannerError",
                            Args::new([
                                text("while scanning a simple key"),
                                world.get(&key, "mark").await?,
                                text("could not find expected ':'"),
                                world
                                    .call(
                                        &world.get(&this, "reader").await?,
                                        "get_mark",
                                        Args::default(),
                                    )
                                    .await?,
                            ]),
                        )
                        .await?,
                    )
                    .await);
                }
                remove_item(
                    world,
                    &world.get(&this, "possible_simple_keys").await?,
                    &level,
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.save_possible_simple_key`
fn scanner_save_possible_simple_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let required = Val::Bool(
            !(world
                .is_true(&world.get(&this, "flow_level").await?)
                .await?)
                && (equal(
                    world,
                    &world.get(&this, "indent").await?,
                    &world.get(&this, "reader.column").await?,
                )
                .await?),
        );
        if world
            .is_true(&world.get(&this, "allow_simple_key").await?)
            .await?
        {
            world
                .call(&this, "remove_possible_simple_key", Args::default())
                .await?;
            let token_number = op(
                world,
                Op::Add,
                &world.get(&this, "tokens_taken").await?,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&this, "tokens").await?]),
                )
                .await?,
            )
            .await?;
            let key = call(
                world,
                "ruamel.yaml.scanner:SimpleKey",
                Args::new([
                    token_number.clone(),
                    required.clone(),
                    world.get(&this, "reader.index").await?,
                    world.get(&this, "reader.line").await?,
                    world.get(&this, "reader.column").await?,
                    world
                        .call(
                            &world.get(&this, "reader").await?,
                            "get_mark",
                            Args::default(),
                        )
                        .await?,
                ]),
            )
            .await?;
            let new_1 = key.clone();
            put_item(
                world,
                &world.get(&this, "possible_simple_keys").await?,
                &world.get(&this, "flow_level").await?,
                new_1,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.remove_possible_simple_key`
fn scanner_remove_possible_simple_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if contains(
            world,
            &world.get(&this, "possible_simple_keys").await?,
            &world.get(&this, "flow_level").await?,
        )
        .await?
        {
            let key = item(
                world,
                &world.get(&this, "possible_simple_keys").await?,
                &world.get(&this, "flow_level").await?,
            )
            .await?;
            if world.is_true(&world.get(&key, "required").await?).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "ruamel.yaml.scanner:ScannerError",
                        Args::new([
                            text("while scanning a simple key"),
                            world.get(&key, "mark").await?,
                            text("could not find expected ':'"),
                            world
                                .call(
                                    &world.get(&this, "reader").await?,
                                    "get_mark",
                                    Args::default(),
                                )
                                .await?,
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            remove_item(
                world,
                &world.get(&this, "possible_simple_keys").await?,
                &world.get(&this, "flow_level").await?,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.unwind_indent`
fn scanner_unwind_indent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let column = locals.take("column");
        if world
            .is_true(
                &call(
                    world,
                    "builtins:bool",
                    Args::new([world.get(&this, "flow_level").await?]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        while ordered(
            world,
            &world.get(&this, "indent").await?,
            &column,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            let mark = world
                .call(
                    &world.get(&this, "reader").await?,
                    "get_mark",
                    Args::default(),
                )
                .await?;
            world
                .set(
                    &this,
                    "indent",
                    world
                        .call(&world.get(&this, "indents").await?, "pop", Args::default())
                        .await?,
                )
                .await?;
            world
                .call(
                    &world.get(&this, "tokens").await?,
                    "append",
                    Args::new([world
                        .call(
                            &world.look_up("ruamel.yaml.scanner:tokens").await?,
                            "BlockEndToken",
                            Args::new([mark.clone(), mark.clone()]),
                        )
                        .await?]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.add_indent`
fn scanner_add_indent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let column = locals.take("column");
        if ordered(
            world,
            &world.get(&this, "indent").await?,
            &column,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            world
                .call(
                    &world.get(&this, "indents").await?,
                    "append",
                    Args::new([world.get(&this, "indent").await?]),
                )
                .await?;
            world.set(&this, "indent", column.clone()).await?;
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool(false))
    })
}

/// `ruamel.yaml.scanner:Scanner.fetch_stream_start`
fn scanner_fetch_stream_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        world
            .call(
                &world.get(&this, "tokens").await?,
                "append",
                Args::new([world
                    .call(
                        &world.look_up("ruamel.yaml.scanner:tokens").await?,
                        "StreamStartToken",
                        Args::new([mark.clone(), mark.clone()])
                            .with("encoding", world.get(&this, "reader.encoding").await?),
                    )
                    .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.fetch_stream_end`
fn scanner_fetch_stream_end(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&this, "unwind_indent", Args::new([Val::Int(-1)]))
            .await?;
        world
            .call(&this, "remove_possible_simple_key", Args::default())
            .await?;
        world
            .set(&this, "allow_simple_key", Val::Bool(false))
            .await?;
        world
            .set(&this, "possible_simple_keys", NewDict::default().done())
            .await?;
        let mark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        world
            .call(
                &world.get(&this, "tokens").await?,
                "append",
                Args::new([world
                    .call(
                        &world.look_up("ruamel.yaml.scanner:tokens").await?,
                        "StreamEndToken",
                        Args::new([mark.clone(), mark.clone()]),
                    )
                    .await?]),
            )
            .await?;
        world.set(&this, "done", Val::Bool(true)).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.fetch_directive`
fn scanner_fetch_directive(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&this, "unwind_indent", Args::new([Val::Int(-1)]))
            .await?;
        world
            .call(&this, "remove_possible_simple_key", Args::default())
            .await?;
        world
            .set(&this, "allow_simple_key", Val::Bool(false))
            .await?;
        world
            .call(
                &world.get(&this, "tokens").await?,
                "append",
                Args::new([world.call(&this, "scan_directive", Args::default()).await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.fetch_document_start`
fn scanner_fetch_document_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "fetch_document_indicator",
                Args::new([world
                    .get(
                        &world.look_up("ruamel.yaml.scanner:tokens").await?,
                        "DocumentStartToken",
                    )
                    .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.fetch_document_end`
fn scanner_fetch_document_end(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "fetch_document_indicator",
                Args::new([world
                    .get(
                        &world.look_up("ruamel.yaml.scanner:tokens").await?,
                        "DocumentEndToken",
                    )
                    .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.fetch_document_indicator`
fn scanner_fetch_document_indicator(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let tokenclass = locals.take("TokenClass");
        world
            .call(&this, "unwind_indent", Args::new([Val::Int(-1)]))
            .await?;
        world
            .call(&this, "remove_possible_simple_key", Args::default())
            .await?;
        world
            .set(&this, "allow_simple_key", Val::Bool(false))
            .await?;
        let start_mark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        world
            .call(
                &world.get(&this, "reader").await?,
                "forward",
                Args::new([Val::Int(3)]),
            )
            .await?;
        let end_mark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        world
            .call(
                &world.get(&this, "tokens").await?,
                "append",
                Args::new([world
                    .call(
                        &tokenclass,
                        "__call__",
                        Args::new([start_mark.clone(), end_mark.clone()]),
                    )
                    .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.fetch_flow_sequence_start`
fn scanner_fetch_flow_sequence_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "fetch_flow_collection_start",
                Args::new([world
                    .get(
                        &world.look_up("ruamel.yaml.scanner:tokens").await?,
                        "FlowSequenceStartToken",
                    )
                    .await?])
                .with("to_push", text("[")),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.fetch_flow_mapping_start`
fn scanner_fetch_flow_mapping_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "fetch_flow_collection_start",
                Args::new([world
                    .get(
                        &world.look_up("ruamel.yaml.scanner:tokens").await?,
                        "FlowMappingStartToken",
                    )
                    .await?])
                .with("to_push", text("{")),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.fetch_flow_collection_start`
fn scanner_fetch_flow_collection_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let tokenclass = locals.take("TokenClass");
        let to_push = locals.take("to_push");
        world
            .call(&this, "save_possible_simple_key", Args::default())
            .await?;
        world
            .call(
                &world.get(&this, "flow_context").await?,
                "append",
                Args::new([to_push.clone()]),
            )
            .await?;
        world
            .set(&this, "allow_simple_key", Val::Bool(true))
            .await?;
        let start_mark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        world
            .call(
                &world.get(&this, "reader").await?,
                "forward",
                Args::default(),
            )
            .await?;
        let end_mark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        world
            .call(
                &world.get(&this, "tokens").await?,
                "append",
                Args::new([world
                    .call(
                        &tokenclass,
                        "__call__",
                        Args::new([start_mark.clone(), end_mark.clone()]),
                    )
                    .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.fetch_flow_sequence_end`
fn scanner_fetch_flow_sequence_end(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "fetch_flow_collection_end",
                Args::new([world
                    .get(
                        &world.look_up("ruamel.yaml.scanner:tokens").await?,
                        "FlowSequenceEndToken",
                    )
                    .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.fetch_flow_mapping_end`
fn scanner_fetch_flow_mapping_end(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "fetch_flow_collection_end",
                Args::new([world
                    .get(
                        &world.look_up("ruamel.yaml.scanner:tokens").await?,
                        "FlowMappingEndToken",
                    )
                    .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.fetch_flow_collection_end`
fn scanner_fetch_flow_collection_end(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let tokenclass = locals.take("TokenClass");
        world
            .call(&this, "remove_possible_simple_key", Args::default())
            .await?;
        let mut done_1 = block(async {
            let _popped = world
                .call(
                    &world.get(&this, "flow_context").await?,
                    "pop",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:IndexError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        done_1?;
        world
            .set(&this, "allow_simple_key", Val::Bool(false))
            .await?;
        let start_mark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        world
            .call(
                &world.get(&this, "reader").await?,
                "forward",
                Args::default(),
            )
            .await?;
        let end_mark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        world
            .call(
                &world.get(&this, "tokens").await?,
                "append",
                Args::new([world
                    .call(
                        &tokenclass,
                        "__call__",
                        Args::new([start_mark.clone(), end_mark.clone()]),
                    )
                    .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.fetch_flow_entry`
fn scanner_fetch_flow_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .set(&this, "allow_simple_key", Val::Bool(true))
            .await?;
        world
            .call(&this, "remove_possible_simple_key", Args::default())
            .await?;
        let start_mark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        world
            .call(
                &world.get(&this, "reader").await?,
                "forward",
                Args::default(),
            )
            .await?;
        let end_mark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        world
            .call(
                &world.get(&this, "tokens").await?,
                "append",
                Args::new([world
                    .call(
                        &world.look_up("ruamel.yaml.scanner:tokens").await?,
                        "FlowEntryToken",
                        Args::new([start_mark.clone(), end_mark.clone()]),
                    )
                    .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.fetch_block_entry`
fn scanner_fetch_block_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world
            .is_true(&world.get(&this, "flow_level").await?)
            .await?)
        {
            if !(world
                .is_true(&world.get(&this, "allow_simple_key").await?)
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "ruamel.yaml.scanner:ScannerError",
                        Args::new([
                            Val::None,
                            Val::None,
                            text("sequence entries are not allowed here"),
                            world
                                .call(
                                    &world.get(&this, "reader").await?,
                                    "get_mark",
                                    Args::default(),
                                )
                                .await?,
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            if world
                .is_true(
                    &world
                        .call(
                            &this,
                            "add_indent",
                            Args::new([world.get(&this, "reader.column").await?]),
                        )
                        .await?,
                )
                .await?
            {
                let mark = world
                    .call(
                        &world.get(&this, "reader").await?,
                        "get_mark",
                        Args::default(),
                    )
                    .await?;
                world
                    .call(
                        &world.get(&this, "tokens").await?,
                        "append",
                        Args::new([world
                            .call(
                                &world.look_up("ruamel.yaml.scanner:tokens").await?,
                                "BlockSequenceStartToken",
                                Args::new([mark.clone(), mark.clone()]),
                            )
                            .await?]),
                    )
                    .await?;
            }
        } else {
        }
        world
            .set(&this, "allow_simple_key", Val::Bool(true))
            .await?;
        world
            .call(&this, "remove_possible_simple_key", Args::default())
            .await?;
        let start_mark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        world
            .call(
                &world.get(&this, "reader").await?,
                "forward",
                Args::default(),
            )
            .await?;
        let end_mark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        world
            .call(
                &world.get(&this, "tokens").await?,
                "append",
                Args::new([world
                    .call(
                        &world.look_up("ruamel.yaml.scanner:tokens").await?,
                        "BlockEntryToken",
                        Args::new([start_mark.clone(), end_mark.clone()]),
                    )
                    .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.fetch_key`
fn scanner_fetch_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world
            .is_true(&world.get(&this, "flow_level").await?)
            .await?)
        {
            if !(world
                .is_true(&world.get(&this, "allow_simple_key").await?)
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "ruamel.yaml.scanner:ScannerError",
                        Args::new([
                            Val::None,
                            Val::None,
                            text("mapping keys are not allowed here"),
                            world
                                .call(
                                    &world.get(&this, "reader").await?,
                                    "get_mark",
                                    Args::default(),
                                )
                                .await?,
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            if world
                .is_true(
                    &world
                        .call(
                            &this,
                            "add_indent",
                            Args::new([world.get(&this, "reader.column").await?]),
                        )
                        .await?,
                )
                .await?
            {
                let mark = world
                    .call(
                        &world.get(&this, "reader").await?,
                        "get_mark",
                        Args::default(),
                    )
                    .await?;
                world
                    .call(
                        &world.get(&this, "tokens").await?,
                        "append",
                        Args::new([world
                            .call(
                                &world.look_up("ruamel.yaml.scanner:tokens").await?,
                                "BlockMappingStartToken",
                                Args::new([mark.clone(), mark.clone()]),
                            )
                            .await?]),
                    )
                    .await?;
            }
        }
        world
            .set(
                &this,
                "allow_simple_key",
                Val::Bool(
                    !(world
                        .is_true(&world.get(&this, "flow_level").await?)
                        .await?),
                ),
            )
            .await?;
        world
            .call(&this, "remove_possible_simple_key", Args::default())
            .await?;
        let start_mark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        world
            .call(
                &world.get(&this, "reader").await?,
                "forward",
                Args::default(),
            )
            .await?;
        let end_mark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        world
            .call(
                &world.get(&this, "tokens").await?,
                "append",
                Args::new([world
                    .call(
                        &world.look_up("ruamel.yaml.scanner:tokens").await?,
                        "KeyToken",
                        Args::new([start_mark.clone(), end_mark.clone()]),
                    )
                    .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.fetch_value`
fn scanner_fetch_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if contains(
            world,
            &world.get(&this, "possible_simple_keys").await?,
            &world.get(&this, "flow_level").await?,
        )
        .await?
        {
            let key = item(
                world,
                &world.get(&this, "possible_simple_keys").await?,
                &world.get(&this, "flow_level").await?,
            )
            .await?;
            remove_item(
                world,
                &world.get(&this, "possible_simple_keys").await?,
                &world.get(&this, "flow_level").await?,
            )
            .await?;
            world
                .call(
                    &world.get(&this, "tokens").await?,
                    "insert",
                    Args::new([
                        op(
                            world,
                            Op::Sub,
                            &world.get(&key, "token_number").await?,
                            &world.get(&this, "tokens_taken").await?,
                        )
                        .await?,
                        world
                            .call(
                                &world.look_up("ruamel.yaml.scanner:tokens").await?,
                                "KeyToken",
                                Args::new([
                                    world.get(&key, "mark").await?,
                                    world.get(&key, "mark").await?,
                                ]),
                            )
                            .await?,
                    ]),
                )
                .await?;
            if !(world
                .is_true(&world.get(&this, "flow_level").await?)
                .await?)
            {
                if world
                    .is_true(
                        &world
                            .call(
                                &this,
                                "add_indent",
                                Args::new([world.get(&key, "column").await?]),
                            )
                            .await?,
                    )
                    .await?
                {
                    world
                        .call(
                            &world.get(&this, "tokens").await?,
                            "insert",
                            Args::new([
                                op(
                                    world,
                                    Op::Sub,
                                    &world.get(&key, "token_number").await?,
                                    &world.get(&this, "tokens_taken").await?,
                                )
                                .await?,
                                world
                                    .call(
                                        &world.look_up("ruamel.yaml.scanner:tokens").await?,
                                        "BlockMappingStartToken",
                                        Args::new([
                                            world.get(&key, "mark").await?,
                                            world.get(&key, "mark").await?,
                                        ]),
                                    )
                                    .await?,
                            ]),
                        )
                        .await?;
                }
            }
            world
                .set(&this, "allow_simple_key", Val::Bool(false))
                .await?;
        } else {
            if !(world
                .is_true(&world.get(&this, "flow_level").await?)
                .await?)
            {
                if !(world
                    .is_true(&world.get(&this, "allow_simple_key").await?)
                    .await?)
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "ruamel.yaml.scanner:ScannerError",
                            Args::new([
                                Val::None,
                                Val::None,
                                text("mapping values are not allowed here"),
                                world
                                    .call(
                                        &world.get(&this, "reader").await?,
                                        "get_mark",
                                        Args::default(),
                                    )
                                    .await?,
                            ]),
                        )
                        .await?,
                    )
                    .await);
                }
            }
            if !(world
                .is_true(&world.get(&this, "flow_level").await?)
                .await?)
            {
                if world
                    .is_true(
                        &world
                            .call(
                                &this,
                                "add_indent",
                                Args::new([world.get(&this, "reader.column").await?]),
                            )
                            .await?,
                    )
                    .await?
                {
                    let mark = world
                        .call(
                            &world.get(&this, "reader").await?,
                            "get_mark",
                            Args::default(),
                        )
                        .await?;
                    world
                        .call(
                            &world.get(&this, "tokens").await?,
                            "append",
                            Args::new([world
                                .call(
                                    &world.look_up("ruamel.yaml.scanner:tokens").await?,
                                    "BlockMappingStartToken",
                                    Args::new([mark.clone(), mark.clone()]),
                                )
                                .await?]),
                        )
                        .await?;
                }
            }
            world
                .set(
                    &this,
                    "allow_simple_key",
                    Val::Bool(
                        !(world
                            .is_true(&world.get(&this, "flow_level").await?)
                            .await?),
                    ),
                )
                .await?;
            world
                .call(&this, "remove_possible_simple_key", Args::default())
                .await?;
        }
        let start_mark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        world
            .call(
                &world.get(&this, "reader").await?,
                "forward",
                Args::default(),
            )
            .await?;
        let end_mark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        world
            .call(
                &world.get(&this, "tokens").await?,
                "append",
                Args::new([world
                    .call(
                        &world.look_up("ruamel.yaml.scanner:tokens").await?,
                        "ValueToken",
                        Args::new([start_mark.clone(), end_mark.clone()]),
                    )
                    .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.fetch_alias`
fn scanner_fetch_alias(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&this, "save_possible_simple_key", Args::default())
            .await?;
        world
            .set(&this, "allow_simple_key", Val::Bool(false))
            .await?;
        world
            .call(
                &world.get(&this, "tokens").await?,
                "append",
                Args::new([world
                    .call(
                        &this,
                        "scan_anchor",
                        Args::new([world
                            .get(
                                &world.look_up("ruamel.yaml.scanner:tokens").await?,
                                "AliasToken",
                            )
                            .await?]),
                    )
                    .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.fetch_anchor`
fn scanner_fetch_anchor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&this, "save_possible_simple_key", Args::default())
            .await?;
        world
            .set(&this, "allow_simple_key", Val::Bool(false))
            .await?;
        world
            .call(
                &world.get(&this, "tokens").await?,
                "append",
                Args::new([world
                    .call(
                        &this,
                        "scan_anchor",
                        Args::new([world
                            .get(
                                &world.look_up("ruamel.yaml.scanner:tokens").await?,
                                "AnchorToken",
                            )
                            .await?]),
                    )
                    .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.fetch_tag`
fn scanner_fetch_tag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&this, "save_possible_simple_key", Args::default())
            .await?;
        world
            .set(&this, "allow_simple_key", Val::Bool(false))
            .await?;
        world
            .call(
                &world.get(&this, "tokens").await?,
                "append",
                Args::new([world.call(&this, "scan_tag", Args::default()).await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.fetch_literal`
fn scanner_fetch_literal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "fetch_block_scalar",
                Args::default().with("style", text("|")),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.fetch_folded`
fn scanner_fetch_folded(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "fetch_block_scalar",
                Args::default().with("style", text(">")),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.fetch_block_scalar`
fn scanner_fetch_block_scalar(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let style = locals.take("style");
        world
            .set(&this, "allow_simple_key", Val::Bool(true))
            .await?;
        world
            .call(&this, "remove_possible_simple_key", Args::default())
            .await?;
        world
            .call(
                &world.get(&this, "tokens").await?,
                "append",
                Args::new([world
                    .call(&this, "scan_block_scalar", Args::new([style.clone()]))
                    .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.fetch_single`
fn scanner_fetch_single(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "fetch_flow_scalar",
                Args::default().with("style", text("'")),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.fetch_double`
fn scanner_fetch_double(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "fetch_flow_scalar",
                Args::default().with("style", text("\"")),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.fetch_flow_scalar`
fn scanner_fetch_flow_scalar(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let style = locals.take("style");
        world
            .call(&this, "save_possible_simple_key", Args::default())
            .await?;
        world
            .set(&this, "allow_simple_key", Val::Bool(false))
            .await?;
        world
            .call(
                &world.get(&this, "tokens").await?,
                "append",
                Args::new([world
                    .call(&this, "scan_flow_scalar", Args::new([style.clone()]))
                    .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.fetch_plain`
fn scanner_fetch_plain(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&this, "save_possible_simple_key", Args::default())
            .await?;
        world
            .set(&this, "allow_simple_key", Val::Bool(false))
            .await?;
        world
            .call(
                &world.get(&this, "tokens").await?,
                "append",
                Args::new([world.call(&this, "scan_plain", Args::default()).await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.check_directive`
fn scanner_check_directive(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if equal(
            world,
            &world.get(&this, "reader.column").await?,
            &Val::Int(0),
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.check_document_start`
fn scanner_check_document_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if equal(
            world,
            &world.get(&this, "reader.column").await?,
            &Val::Int(0),
        )
        .await?
        {
            if (equal(
                world,
                &world
                    .call(
                        &world.get(&this, "reader").await?,
                        "prefix",
                        Args::new([Val::Int(3)]),
                    )
                    .await?,
                &text("---"),
            )
            .await?)
                && (contains(
                    world,
                    &world
                        .look_up("ruamel.yaml.scanner:_THE_END_SPACE_TAB")
                        .await?,
                    &world
                        .call(
                            &world.get(&this, "reader").await?,
                            "peek",
                            Args::new([Val::Int(3)]),
                        )
                        .await?,
                )
                .await?)
            {
                return Ok(Val::Bool(true));
            }
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.check_document_end`
fn scanner_check_document_end(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if equal(
            world,
            &world.get(&this, "reader.column").await?,
            &Val::Int(0),
        )
        .await?
        {
            if (equal(
                world,
                &world
                    .call(
                        &world.get(&this, "reader").await?,
                        "prefix",
                        Args::new([Val::Int(3)]),
                    )
                    .await?,
                &text("..."),
            )
            .await?)
                && (contains(
                    world,
                    &world
                        .look_up("ruamel.yaml.scanner:_THE_END_SPACE_TAB")
                        .await?,
                    &world
                        .call(
                            &world.get(&this, "reader").await?,
                            "peek",
                            Args::new([Val::Int(3)]),
                        )
                        .await?,
                )
                .await?)
            {
                return Ok(Val::Bool(true));
            }
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.check_block_entry`
fn scanner_check_block_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(Val::Bool(
            contains(
                world,
                &world
                    .look_up("ruamel.yaml.scanner:_THE_END_SPACE_TAB")
                    .await?,
                &world
                    .call(
                        &world.get(&this, "reader").await?,
                        "peek",
                        Args::new([Val::Int(1)]),
                    )
                    .await?,
            )
            .await?,
        ))
    })
}

/// `ruamel.yaml.scanner:Scanner.check_key`
fn scanner_check_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(
                &call(
                    world,
                    "builtins:bool",
                    Args::new([world.get(&this, "flow_level").await?]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool(
            contains(
                world,
                &world
                    .look_up("ruamel.yaml.scanner:_THE_END_SPACE_TAB")
                    .await?,
                &world
                    .call(
                        &world.get(&this, "reader").await?,
                        "peek",
                        Args::new([Val::Int(1)]),
                    )
                    .await?,
            )
            .await?,
        ))
    })
}

/// `ruamel.yaml.scanner:Scanner.check_value`
fn scanner_check_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if equal(
            world,
            &world.get(&this, "scanner_processing_version").await?,
            &Val::tuple([Val::Int(1), Val::Int(1)]),
        )
        .await?
        {
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:bool",
                        Args::new([world.get(&this, "flow_level").await?]),
                    )
                    .await?,
                )
                .await?
            {
                return Ok(Val::Bool(true));
            }
        } else if world
            .is_true(
                &call(
                    world,
                    "builtins:bool",
                    Args::new([world.get(&this, "flow_level").await?]),
                )
                .await?,
            )
            .await?
        {
            if equal(
                world,
                &item(
                    world,
                    &world.get(&this, "flow_context").await?,
                    &Val::Int(-1),
                )
                .await?,
                &text("["),
            )
            .await?
            {
                if !contains(
                    world,
                    &world
                        .look_up("ruamel.yaml.scanner:_THE_END_SPACE_TAB")
                        .await?,
                    &world
                        .call(
                            &world.get(&this, "reader").await?,
                            "peek",
                            Args::new([Val::Int(1)]),
                        )
                        .await?,
                )
                .await?
                {
                    return Ok(Val::Bool(false));
                }
            } else if world.is_true(&world.get(&this, "tokens").await?).await?
                && world
                    .is_instance(
                        &item(world, &world.get(&this, "tokens").await?, &Val::Int(-1)).await?,
                        &world
                            .get(
                                &world.look_up("ruamel.yaml.scanner:tokens").await?,
                                "ValueToken",
                            )
                            .await?,
                    )
                    .await?
            {
                if !contains(
                    world,
                    &world
                        .look_up("ruamel.yaml.scanner:_THE_END_SPACE_TAB")
                        .await?,
                    &world
                        .call(
                            &world.get(&this, "reader").await?,
                            "peek",
                            Args::new([Val::Int(1)]),
                        )
                        .await?,
                )
                .await?
                {
                    return Ok(Val::Bool(false));
                }
            }
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool(
            contains(
                world,
                &world
                    .look_up("ruamel.yaml.scanner:_THE_END_SPACE_TAB")
                    .await?,
                &world
                    .call(
                        &world.get(&this, "reader").await?,
                        "peek",
                        Args::new([Val::Int(1)]),
                    )
                    .await?,
            )
            .await?,
        ))
    })
}

/// `ruamel.yaml.scanner:Scanner.check_plain`
fn scanner_check_plain(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let srp = world.get(&this, "reader.peek").await?;
        let ch = world.call(&srp, "__call__", Args::default()).await?;
        if equal(
            world,
            &world.get(&this, "scanner_processing_version").await?,
            &Val::tuple([Val::Int(1), Val::Int(1)]),
        )
        .await?
        {
            return Ok({
                let first_3 = Val::Bool(
                    !contains(
                        world,
                        &text("\u{0} \t\r\n\u{85}\u{2028}\u{2029}-?:,[]{}#&*!|>'\"%@`"),
                        &ch,
                    )
                    .await?,
                );
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    {
                        let first_2 = Val::Bool(
                            !contains(
                                world,
                                &world
                                    .look_up("ruamel.yaml.scanner:_THE_END_SPACE_TAB")
                                    .await?,
                                &world
                                    .call(&srp, "__call__", Args::new([Val::Int(1)]))
                                    .await?,
                            )
                            .await?,
                        );
                        if world.is_true(&first_2).await? {
                            {
                                let first_1 = Val::Bool(equal(world, &ch, &text("-")).await?);
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    Val::Bool(
                                        !(world
                                            .is_true(&world.get(&this, "flow_level").await?)
                                            .await?)
                                            && (contains(world, &text("?:"), &ch).await?),
                                    )
                                }
                            }
                        } else {
                            first_2
                        }
                    }
                }
            });
        }
        if !contains(
            world,
            &text("\u{0} \t\r\n\u{85}\u{2028}\u{2029}-?:,[]{}#&*!|>'\"%@`"),
            &ch,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        let ch1 = world
            .call(&srp, "__call__", Args::new([Val::Int(1)]))
            .await?;
        if (equal(world, &ch, &text("-")).await?)
            && (!contains(
                world,
                &world
                    .look_up("ruamel.yaml.scanner:_THE_END_SPACE_TAB")
                    .await?,
                &ch1,
            )
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        if (equal(world, &ch, &text(":")).await?)
            && world
                .is_true(
                    &call(
                        world,
                        "builtins:bool",
                        Args::new([world.get(&this, "flow_level").await?]),
                    )
                    .await?,
                )
                .await?
            && (!contains(
                world,
                &world.look_up("ruamel.yaml.scanner:_SPACE_TAB").await?,
                &ch1,
            )
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        Ok({
            let first_5 = Val::Bool(
                !contains(
                    world,
                    &world
                        .look_up("ruamel.yaml.scanner:_THE_END_SPACE_TAB")
                        .await?,
                    &world
                        .call(&srp, "__call__", Args::new([Val::Int(1)]))
                        .await?,
                )
                .await?,
            );
            if world.is_true(&first_5).await? {
                {
                    let first_4 = Val::Bool(equal(world, &ch, &text("-")).await?);
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        Val::Bool(
                            !(world
                                .is_true(&world.get(&this, "flow_level").await?)
                                .await?)
                                && (contains(world, &text("?:"), &ch).await?),
                        )
                    }
                }
            } else {
                first_5
            }
        })
    })
}

/// `ruamel.yaml.scanner:Scanner.scan_to_next_token`
fn scanner_scan_to_next_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let srp = world.get(&this, "reader.peek").await?;
        let srf = world.get(&this, "reader.forward").await?;
        if (equal(
            world,
            &world.get(&this, "reader.index").await?,
            &Val::Int(0),
        )
        .await?)
            && (equal(
                world,
                &world.call(&srp, "__call__", Args::default()).await?,
                &text("\u{feff}"),
            )
            .await?)
        {
            world.call(&srf, "__call__", Args::default()).await?;
        }
        let mut found = Val::Bool(false);
        let the_end = world.look_up("ruamel.yaml.scanner:_THE_END").await?;
        let white_space = if ordered(
            world,
            &world.get(&this, "flow_level").await?,
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            text(" \t")
        } else {
            text(" ")
        };
        while !world.is_true(&found).await? {
            while contains(
                world,
                &white_space,
                &world.call(&srp, "__call__", Args::default()).await?,
            )
            .await?
            {
                world.call(&srf, "__call__", Args::default()).await?;
            }
            if equal(
                world,
                &world.call(&srp, "__call__", Args::default()).await?,
                &text("#"),
            )
            .await?
            {
                while !contains(
                    world,
                    &the_end,
                    &world.call(&srp, "__call__", Args::default()).await?,
                )
                .await?
                {
                    world.call(&srf, "__call__", Args::default()).await?;
                }
            }
            if world
                .is_true(
                    &world
                        .call(&this, "scan_line_break", Args::default())
                        .await?,
                )
                .await?
            {
                if !(world
                    .is_true(&world.get(&this, "flow_level").await?)
                    .await?)
                {
                    world
                        .set(&this, "allow_simple_key", Val::Bool(true))
                        .await?;
                }
            } else {
                found = Val::Bool(true);
            }
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.scan_directive`
fn scanner_scan_directive(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let srp = world.get(&this, "reader.peek").await?;
        let srf = world.get(&this, "reader.forward").await?;
        let start_mark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        world.call(&srf, "__call__", Args::default()).await?;
        let name = world
            .call(
                &this,
                "scan_directive_name",
                Args::new([start_mark.clone()]),
            )
            .await?;
        let mut value = Val::None;
        let mut end_mark = Val::None;
        if equal(world, &name, &text("YAML")).await? {
            value = world
                .call(
                    &this,
                    "scan_yaml_directive_value",
                    Args::new([start_mark.clone()]),
                )
                .await?;
            end_mark = world
                .call(
                    &world.get(&this, "reader").await?,
                    "get_mark",
                    Args::default(),
                )
                .await?;
        } else if equal(world, &name, &text("TAG")).await? {
            value = world
                .call(
                    &this,
                    "scan_tag_directive_value",
                    Args::new([start_mark.clone()]),
                )
                .await?;
            end_mark = world
                .call(
                    &world.get(&this, "reader").await?,
                    "get_mark",
                    Args::default(),
                )
                .await?;
        } else {
            end_mark = world
                .call(
                    &world.get(&this, "reader").await?,
                    "get_mark",
                    Args::default(),
                )
                .await?;
            while !contains(
                world,
                &world.look_up("ruamel.yaml.scanner:_THE_END").await?,
                &world.call(&srp, "__call__", Args::default()).await?,
            )
            .await?
            {
                world.call(&srf, "__call__", Args::default()).await?;
            }
        }
        world
            .call(
                &this,
                "scan_directive_ignored_line",
                Args::new([start_mark.clone()]),
            )
            .await?;
        world
            .call(
                &world.look_up("ruamel.yaml.scanner:tokens").await?,
                "DirectiveToken",
                Args::new([
                    name.clone(),
                    value.clone(),
                    start_mark.clone(),
                    end_mark.clone(),
                ]),
            )
            .await
    })
}

/// `ruamel.yaml.scanner:Scanner.scan_directive_name`
fn scanner_scan_directive_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let start_mark = locals.take("start_mark");
        let mut length = Val::Int(0);
        let srp = world.get(&this, "reader.peek").await?;
        let mut ch = world
            .call(&srp, "__call__", Args::new([length.clone()]))
            .await?;
        while ('compare: {
            let side_3 = text("0");
            let side_1 = ch.clone();
            if !(ordered(world, &side_3, &side_1, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_2 = text("9");
            if !(ordered(world, &side_1, &side_2, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            true
        }) || ('compare: {
            let side_6 = text("A");
            let side_4 = ch.clone();
            if !(ordered(world, &side_6, &side_4, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_5 = text("Z");
            if !(ordered(world, &side_4, &side_5, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            true
        }) || ('compare: {
            let side_9 = text("a");
            let side_7 = ch.clone();
            if !(ordered(world, &side_9, &side_7, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_8 = text("z");
            if !(ordered(world, &side_7, &side_8, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            true
        }) || (contains(world, &text("-_:."), &ch).await?)
        {
            length = change(world, Op::Add, &length, &Val::Int(1)).await?;
            ch = world
                .call(&srp, "__call__", Args::new([length.clone()]))
                .await?;
        }
        if !world.is_true(&length).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.scanner:ScannerError",
                    Args::new([
                        text("while scanning a directive"),
                        start_mark.clone(),
                        {
                            let mut shown_10 = String::new();
                            shown_10
                                .push_str("expected alphabetic or numeric character, but found ");
                            shown_10 += &shown(world, &ch, 'r', "").await?;
                            Val::from(shown_10)
                        },
                        world
                            .call(
                                &world.get(&this, "reader").await?,
                                "get_mark",
                                Args::default(),
                            )
                            .await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        let value = world
            .call(
                &world.get(&this, "reader").await?,
                "prefix",
                Args::new([length.clone()]),
            )
            .await?;
        world
            .call(
                &world.get(&this, "reader").await?,
                "forward",
                Args::new([length.clone()]),
            )
            .await?;
        ch = world.call(&srp, "__call__", Args::default()).await?;
        if !contains(world, &text("\u{0} \r\n\u{85}\u{2028}\u{2029}"), &ch).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.scanner:ScannerError",
                    Args::new([
                        text("while scanning a directive"),
                        start_mark.clone(),
                        {
                            let mut shown_11 = String::new();
                            shown_11
                                .push_str("expected alphabetic or numeric character, but found ");
                            shown_11 += &shown(world, &ch, 'r', "").await?;
                            Val::from(shown_11)
                        },
                        world
                            .call(
                                &world.get(&this, "reader").await?,
                                "get_mark",
                                Args::default(),
                            )
                            .await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        Ok(value.clone())
    })
}

/// `ruamel.yaml.scanner:Scanner.scan_yaml_directive_value`
fn scanner_scan_yaml_directive_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let start_mark = locals.take("start_mark");
        let srp = world.get(&this, "reader.peek").await?;
        let srf = world.get(&this, "reader.forward").await?;
        while equal(
            world,
            &world.call(&srp, "__call__", Args::default()).await?,
            &text(" "),
        )
        .await?
        {
            world.call(&srf, "__call__", Args::default()).await?;
        }
        let major = world
            .call(
                &this,
                "scan_yaml_directive_number",
                Args::new([start_mark.clone()]),
            )
            .await?;
        if !equal(
            world,
            &world.call(&srp, "__call__", Args::default()).await?,
            &text("."),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.scanner:ScannerError",
                    Args::new([
                        text("while scanning a directive"),
                        start_mark.clone(),
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("expected a digit or '.', but found ");
                            shown_1 += &shown(
                                world,
                                &world.call(&srp, "__call__", Args::default()).await?,
                                'r',
                                "",
                            )
                            .await?;
                            Val::from(shown_1)
                        },
                        world
                            .call(
                                &world.get(&this, "reader").await?,
                                "get_mark",
                                Args::default(),
                            )
                            .await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        world.call(&srf, "__call__", Args::default()).await?;
        let minor = world
            .call(
                &this,
                "scan_yaml_directive_number",
                Args::new([start_mark.clone()]),
            )
            .await?;
        if !contains(
            world,
            &text("\u{0} \r\n\u{85}\u{2028}\u{2029}"),
            &world.call(&srp, "__call__", Args::default()).await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.scanner:ScannerError",
                    Args::new([
                        text("while scanning a directive"),
                        start_mark.clone(),
                        {
                            let mut shown_2 = String::new();
                            shown_2.push_str("expected a digit or '.', but found ");
                            shown_2 += &shown(
                                world,
                                &world.call(&srp, "__call__", Args::default()).await?,
                                'r',
                                "",
                            )
                            .await?;
                            Val::from(shown_2)
                        },
                        world
                            .call(
                                &world.get(&this, "reader").await?,
                                "get_mark",
                                Args::default(),
                            )
                            .await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        world
            .set(
                &this,
                "yaml_version",
                Val::tuple([major.clone(), minor.clone()]),
            )
            .await?;
        let new_3 = call(
            world,
            "ruamel.yaml.scanner:Version",
            Args::new([major.clone(), minor.clone()]),
        )
        .await?;
        world
            .set(
                &item(
                    world,
                    &world.get(&this, "loader.doc_infos").await?,
                    &Val::Int(-1),
                )
                .await?,
                "doc_version",
                new_3,
            )
            .await?;
        world.get(&this, "yaml_version").await
    })
}

/// `ruamel.yaml.scanner:Scanner.scan_yaml_directive_number`
fn scanner_scan_yaml_directive_number(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let start_mark = locals.take("start_mark");
        let srp = world.get(&this, "reader.peek").await?;
        let srf = world.get(&this, "reader.forward").await?;
        let ch = world.call(&srp, "__call__", Args::default()).await?;
        if !('compare: {
            let side_4 = text("0");
            let side_2 = ch.clone();
            if !(ordered(world, &side_4, &side_2, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_3 = text("9");
            if !(ordered(world, &side_2, &side_3, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            true
        }) {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.scanner:ScannerError",
                    Args::new([
                        text("while scanning a directive"),
                        start_mark.clone(),
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("expected a digit, but found ");
                            shown_1 += &shown(world, &ch, 'r', "").await?;
                            Val::from(shown_1)
                        },
                        world
                            .call(
                                &world.get(&this, "reader").await?,
                                "get_mark",
                                Args::default(),
                            )
                            .await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        let mut length = Val::Int(0);
        while 'compare: {
            let side_7 = text("0");
            let side_5 = world
                .call(&srp, "__call__", Args::new([length.clone()]))
                .await?;
            if !(ordered(world, &side_7, &side_5, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_6 = text("9");
            if !(ordered(world, &side_5, &side_6, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            true
        } {
            length = change(world, Op::Add, &length, &Val::Int(1)).await?;
        }
        let value = call(
            world,
            "builtins:int",
            Args::new([world
                .call(
                    &world.get(&this, "reader").await?,
                    "prefix",
                    Args::new([length.clone()]),
                )
                .await?]),
        )
        .await?;
        world
            .call(&srf, "__call__", Args::new([length.clone()]))
            .await?;
        Ok(value.clone())
    })
}

/// `ruamel.yaml.scanner:Scanner.scan_tag_directive_value`
fn scanner_scan_tag_directive_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let start_mark = locals.take("start_mark");
        let srp = world.get(&this, "reader.peek").await?;
        let srf = world.get(&this, "reader.forward").await?;
        while equal(
            world,
            &world.call(&srp, "__call__", Args::default()).await?,
            &text(" "),
        )
        .await?
        {
            world.call(&srf, "__call__", Args::default()).await?;
        }
        let handle = world
            .call(
                &this,
                "scan_tag_directive_handle",
                Args::new([start_mark.clone()]),
            )
            .await?;
        while equal(
            world,
            &world.call(&srp, "__call__", Args::default()).await?,
            &text(" "),
        )
        .await?
        {
            world.call(&srf, "__call__", Args::default()).await?;
        }
        let prefix = world
            .call(
                &this,
                "scan_tag_directive_prefix",
                Args::new([start_mark.clone()]),
            )
            .await?;
        let ret_val = Val::tuple([handle.clone(), prefix.clone()]);
        world
            .call(
                &world.get(&this, "tag_directives").await?,
                "append",
                Args::new([ret_val.clone()]),
            )
            .await?;
        Ok(ret_val.clone())
    })
}

/// `ruamel.yaml.scanner:Scanner.scan_tag_directive_handle`
fn scanner_scan_tag_directive_handle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let start_mark = locals.take("start_mark");
        let value = world
            .call(
                &this,
                "scan_tag_handle",
                Args::new([text("directive"), start_mark.clone()]),
            )
            .await?;
        let ch = world
            .call(&world.get(&this, "reader").await?, "peek", Args::default())
            .await?;
        if !equal(world, &ch, &text(" ")).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.scanner:ScannerError",
                    Args::new([
                        text("while scanning a directive"),
                        start_mark.clone(),
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("expected ' ', but found ");
                            shown_1 += &shown(world, &ch, 'r', "").await?;
                            Val::from(shown_1)
                        },
                        world
                            .call(
                                &world.get(&this, "reader").await?,
                                "get_mark",
                                Args::default(),
                            )
                            .await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        Ok(value.clone())
    })
}

/// `ruamel.yaml.scanner:Scanner.scan_tag_directive_prefix`
fn scanner_scan_tag_directive_prefix(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let start_mark = locals.take("start_mark");
        let value = world
            .call(
                &this,
                "scan_tag_uri",
                Args::new([text("directive"), start_mark.clone()]),
            )
            .await?;
        let ch = world
            .call(&world.get(&this, "reader").await?, "peek", Args::default())
            .await?;
        if !contains(world, &text("\u{0} \r\n\u{85}\u{2028}\u{2029}"), &ch).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.scanner:ScannerError",
                    Args::new([
                        text("while scanning a directive"),
                        start_mark.clone(),
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("expected ' ', but found ");
                            shown_1 += &shown(world, &ch, 'r', "").await?;
                            Val::from(shown_1)
                        },
                        world
                            .call(
                                &world.get(&this, "reader").await?,
                                "get_mark",
                                Args::default(),
                            )
                            .await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        Ok(value.clone())
    })
}

/// `ruamel.yaml.scanner:Scanner.scan_directive_ignored_line`
fn scanner_scan_directive_ignored_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let start_mark = locals.take("start_mark");
        let srp = world.get(&this, "reader.peek").await?;
        let srf = world.get(&this, "reader.forward").await?;
        while equal(
            world,
            &world.call(&srp, "__call__", Args::default()).await?,
            &text(" "),
        )
        .await?
        {
            world.call(&srf, "__call__", Args::default()).await?;
        }
        if equal(
            world,
            &world.call(&srp, "__call__", Args::default()).await?,
            &text("#"),
        )
        .await?
        {
            while !contains(
                world,
                &world.look_up("ruamel.yaml.scanner:_THE_END").await?,
                &world.call(&srp, "__call__", Args::default()).await?,
            )
            .await?
            {
                world.call(&srf, "__call__", Args::default()).await?;
            }
        }
        let ch = world.call(&srp, "__call__", Args::default()).await?;
        if !contains(
            world,
            &world.look_up("ruamel.yaml.scanner:_THE_END").await?,
            &ch,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.scanner:ScannerError",
                    Args::new([
                        text("while scanning a directive"),
                        start_mark.clone(),
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("expected a comment or a line break, but found ");
                            shown_1 += &shown(world, &ch, 'r', "").await?;
                            Val::from(shown_1)
                        },
                        world
                            .call(
                                &world.get(&this, "reader").await?,
                                "get_mark",
                                Args::default(),
                            )
                            .await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(&this, "scan_line_break", Args::default())
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:Scanner.scan_anchor`
fn scanner_scan_anchor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let tokenclass = locals.take("TokenClass");
        let srp = world.get(&this, "reader.peek").await?;
        let start_mark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        let indicator = world.call(&srp, "__call__", Args::default()).await?;
        let mut name = Val::None;
        if equal(world, &indicator, &text("*")).await? {
            name = text("alias");
        } else {
            name = text("anchor");
        }
        world
            .call(
                &world.get(&this, "reader").await?,
                "forward",
                Args::default(),
            )
            .await?;
        let mut length = Val::Int(0);
        let mut ch = world
            .call(&srp, "__call__", Args::new([length.clone()]))
            .await?;
        while world
            .is_true(
                &call(
                    world,
                    "ruamel.yaml.scanner:check_anchorname_char",
                    Args::new([ch.clone()]),
                )
                .await?,
            )
            .await?
        {
            length = change(world, Op::Add, &length, &Val::Int(1)).await?;
            ch = world
                .call(&srp, "__call__", Args::new([length.clone()]))
                .await?;
        }
        if !world.is_true(&length).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.scanner:ScannerError",
                    Args::new([
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("while scanning an ");
                            shown_1 += &shown(world, &name, 's', "").await?;
                            Val::from(shown_1)
                        },
                        start_mark.clone(),
                        {
                            let mut shown_2 = String::new();
                            shown_2
                                .push_str("expected alphabetic or numeric character, but found ");
                            shown_2 += &shown(world, &ch, 'r', "").await?;
                            Val::from(shown_2)
                        },
                        world
                            .call(
                                &world.get(&this, "reader").await?,
                                "get_mark",
                                Args::default(),
                            )
                            .await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        let value = world
            .call(
                &world.get(&this, "reader").await?,
                "prefix",
                Args::new([length.clone()]),
            )
            .await?;
        world
            .call(
                &world.get(&this, "reader").await?,
                "forward",
                Args::new([length.clone()]),
            )
            .await?;
        if !contains(
            world,
            &text("\u{0} \t\r\n\u{85}\u{2028}\u{2029}?:,[]{}%@`"),
            &ch,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.scanner:ScannerError",
                    Args::new([
                        {
                            let mut shown_3 = String::new();
                            shown_3.push_str("while scanning an ");
                            shown_3 += &shown(world, &name, 's', "").await?;
                            Val::from(shown_3)
                        },
                        start_mark.clone(),
                        {
                            let mut shown_4 = String::new();
                            shown_4
                                .push_str("expected alphabetic or numeric character, but found ");
                            shown_4 += &shown(world, &ch, 'r', "").await?;
                            Val::from(shown_4)
                        },
                        world
                            .call(
                                &world.get(&this, "reader").await?,
                                "get_mark",
                                Args::default(),
                            )
                            .await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        let end_mark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        world
            .call(
                &tokenclass,
                "__call__",
                Args::new([value.clone(), start_mark.clone(), end_mark.clone()]),
            )
            .await
    })
}

/// `ruamel.yaml.scanner:Scanner.scan_tag`
fn scanner_scan_tag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut srp = world.get(&this, "reader.peek").await?;
        let start_mark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        let mut ch = world
            .call(&srp, "__call__", Args::new([Val::Int(1)]))
            .await?;
        let mut short_handle = text("!");
        if equal(world, &ch, &text("!")).await? {
            short_handle = text("!!");
            world
                .call(
                    &world.get(&this, "reader").await?,
                    "forward",
                    Args::default(),
                )
                .await?;
            srp = world.get(&this, "reader.peek").await?;
            ch = world
                .call(&srp, "__call__", Args::new([Val::Int(1)]))
                .await?;
        }
        let mut handle = Val::None;
        let mut suffix = Val::None;
        if equal(world, &ch, &text("<")).await? {
            handle = Val::None;
            world
                .call(
                    &world.get(&this, "reader").await?,
                    "forward",
                    Args::new([Val::Int(2)]),
                )
                .await?;
            suffix = world
                .call(
                    &this,
                    "scan_tag_uri",
                    Args::new([text("tag"), start_mark.clone()]),
                )
                .await?;
            if !equal(
                world,
                &world.call(&srp, "__call__", Args::default()).await?,
                &text(">"),
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "ruamel.yaml.scanner:ScannerError",
                        Args::new([
                            text("while parsing a tag"),
                            start_mark.clone(),
                            {
                                let mut shown_1 = String::new();
                                shown_1.push_str("expected '>' but found ");
                                shown_1 += &shown(
                                    world,
                                    &world.call(&srp, "__call__", Args::default()).await?,
                                    'r',
                                    "",
                                )
                                .await?;
                                Val::from(shown_1)
                            },
                            world
                                .call(
                                    &world.get(&this, "reader").await?,
                                    "get_mark",
                                    Args::default(),
                                )
                                .await?,
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            world
                .call(
                    &world.get(&this, "reader").await?,
                    "forward",
                    Args::default(),
                )
                .await?;
        } else if contains(
            world,
            &world
                .look_up("ruamel.yaml.scanner:_THE_END_SPACE_TAB")
                .await?,
            &ch,
        )
        .await?
        {
            handle = Val::None;
            suffix = short_handle.clone();
            world
                .call(
                    &world.get(&this, "reader").await?,
                    "forward",
                    Args::default(),
                )
                .await?;
        } else {
            let mut length = Val::Int(1);
            let mut use_handle = Val::Bool(false);
            while !contains(world, &text("\u{0} \r\n\u{85}\u{2028}\u{2029}"), &ch).await? {
                if equal(world, &ch, &text("!")).await? {
                    use_handle = Val::Bool(true);
                    break;
                }
                length = change(world, Op::Add, &length, &Val::Int(1)).await?;
                ch = world
                    .call(&srp, "__call__", Args::new([length.clone()]))
                    .await?;
            }
            handle = short_handle.clone();
            if world.is_true(&use_handle).await? {
                handle = world
                    .call(
                        &this,
                        "scan_tag_handle",
                        Args::new([text("tag"), start_mark.clone()]),
                    )
                    .await?;
            } else {
                handle = short_handle.clone();
                world
                    .call(
                        &world.get(&this, "reader").await?,
                        "forward",
                        Args::default(),
                    )
                    .await?;
            }
            suffix = world
                .call(
                    &this,
                    "scan_tag_uri",
                    Args::new([text("tag"), start_mark.clone()]),
                )
                .await?;
        }
        ch = world.call(&srp, "__call__", Args::default()).await?;
        if !contains(world, &text("\u{0} \r\n\u{85}\u{2028}\u{2029}"), &ch).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.scanner:ScannerError",
                    Args::new([
                        text("while scanning a tag"),
                        start_mark.clone(),
                        {
                            let mut shown_2 = String::new();
                            shown_2.push_str("expected ' ', but found ");
                            shown_2 += &shown(world, &ch, 'r', "").await?;
                            Val::from(shown_2)
                        },
                        world
                            .call(
                                &world.get(&this, "reader").await?,
                                "get_mark",
                                Args::default(),
                            )
                            .await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        let value = Val::tuple([handle.clone(), suffix.clone()]);
        let end_mark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        world
            .call(
                &world.look_up("ruamel.yaml.scanner:tokens").await?,
                "TagToken",
                Args::new([value.clone(), start_mark.clone(), end_mark.clone()]),
            )
            .await
    })
}

/// `ruamel.yaml.scanner:Scanner.scan_block_scalar`
fn scanner_scan_block_scalar(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let style = locals.take("style");
        let rt = locals.take("rt");
        let srp = world.get(&this, "reader.peek").await?;
        let mut folded = Val::None;
        if equal(world, &style, &text(">")).await? {
            folded = Val::Bool(true);
        } else {
            folded = Val::Bool(false);
        }
        let chunks = list(vec![]);
        let start_mark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        world
            .call(
                &world.get(&this, "reader").await?,
                "forward",
                Args::default(),
            )
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(
                    &this,
                    "scan_block_scalar_indicators",
                    Args::new([start_mark.clone()]),
                )
                .await?,
        )
        .await?;
        let chomping = part_1;
        let increment = part_2;
        let block_scalar_comment = world
            .call(
                &this,
                "scan_block_scalar_ignored_line",
                Args::new([start_mark.clone()]),
            )
            .await?;
        let mut min_indent = op(
            world,
            Op::Add,
            &world.get(&this, "indent").await?,
            &Val::Int(1),
        )
        .await?;
        let mut breaks = Val::None;
        let mut end_mark = Val::None;
        let mut indent = Val::None;
        if increment.is_none() {
            if (ordered(world, &min_indent, &Val::Int(1), std::cmp::Ordering::is_lt).await?)
                && ((!contains(world, &text("|>"), &style).await?)
                    || ((equal(
                        world,
                        &world.get(&this, "scanner_processing_version").await?,
                        &Val::tuple([Val::Int(1), Val::Int(1)]),
                    )
                    .await?)
                        && world
                            .is_true(
                                &call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([
                                        world.get(&this, "loader").await?,
                                        text("top_level_block_style_scalar_no_indent_error_1_1"),
                                        Val::Bool(false),
                                    ]),
                                )
                                .await?,
                            )
                            .await?))
            {
                min_indent = Val::Int(1);
            }
            let [part_3, part_4, part_5] = unpack(
                world,
                &world
                    .call(&this, "scan_block_scalar_indentation", Args::default())
                    .await?,
            )
            .await?;
            breaks = part_3;
            let max_indent = part_4;
            end_mark = part_5;
            indent = call(
                world,
                "builtins:max",
                Args::new([min_indent.clone(), max_indent.clone()]),
            )
            .await?;
        } else {
            if ordered(world, &min_indent, &Val::Int(1), std::cmp::Ordering::is_lt).await? {
                min_indent = Val::Int(1);
            }
            indent = op(
                world,
                Op::Sub,
                &op(world, Op::Add, &min_indent, &increment).await?,
                &Val::Int(1),
            )
            .await?;
            let [part_6, part_7] = unpack(
                world,
                &world
                    .call(
                        &this,
                        "scan_block_scalar_breaks",
                        Args::new([indent.clone()]),
                    )
                    .await?,
            )
            .await?;
            breaks = part_6;
            end_mark = part_7;
        }
        let mut line_break = text("");
        while (equal(world, &world.get(&this, "reader.column").await?, &indent).await?)
            && (!equal(
                world,
                &world.call(&srp, "__call__", Args::default()).await?,
                &text("\u{0}"),
            )
            .await?)
        {
            world
                .call(&chunks, "extend", Args::new([breaks.clone()]))
                .await?;
            let leading_non_space = Val::Bool(
                !contains(
                    world,
                    &text(" \t"),
                    &world.call(&srp, "__call__", Args::default()).await?,
                )
                .await?,
            );
            let mut length = Val::Int(0);
            while !contains(
                world,
                &world.look_up("ruamel.yaml.scanner:_THE_END").await?,
                &world
                    .call(&srp, "__call__", Args::new([length.clone()]))
                    .await?,
            )
            .await?
            {
                length = change(world, Op::Add, &length, &Val::Int(1)).await?;
            }
            world
                .call(
                    &chunks,
                    "append",
                    Args::new([world
                        .call(
                            &world.get(&this, "reader").await?,
                            "prefix",
                            Args::new([length.clone()]),
                        )
                        .await?]),
                )
                .await?;
            world
                .call(
                    &world.get(&this, "reader").await?,
                    "forward",
                    Args::new([length.clone()]),
                )
                .await?;
            line_break = world
                .call(&this, "scan_line_break", Args::default())
                .await?;
            let [part_8, part_9] = unpack(
                world,
                &world
                    .call(
                        &this,
                        "scan_block_scalar_breaks",
                        Args::new([indent.clone()]),
                    )
                    .await?,
            )
            .await?;
            breaks = part_8;
            end_mark = part_9;
            if (contains(world, &text("|>"), &style).await?)
                && (equal(world, &min_indent, &Val::Int(0)).await?)
            {
                if world
                    .is_true(
                        &world
                            .call(&this, "check_document_start", Args::default())
                            .await?,
                    )
                    .await?
                    || world
                        .is_true(
                            &world
                                .call(&this, "check_document_end", Args::default())
                                .await?,
                        )
                        .await?
                {
                    break;
                }
            }
            if (equal(world, &world.get(&this, "reader.column").await?, &indent).await?)
                && (!equal(
                    world,
                    &world.call(&srp, "__call__", Args::default()).await?,
                    &text("\u{0}"),
                )
                .await?)
            {
                if world.is_true(&rt).await?
                    && world.is_true(&folded).await?
                    && (equal(world, &line_break, &text("\n")).await?)
                {
                    world
                        .call(&chunks, "append", Args::new([text("\u{7}")]))
                        .await?;
                }
                if world.is_true(&folded).await?
                    && (equal(world, &line_break, &text("\n")).await?)
                    && world.is_true(&leading_non_space).await?
                    && (!contains(
                        world,
                        &text(" \t"),
                        &world.call(&srp, "__call__", Args::default()).await?,
                    )
                    .await?)
                {
                    if !world.is_true(&breaks).await? {
                        world
                            .call(&chunks, "append", Args::new([text(" ")]))
                            .await?;
                    }
                } else {
                    world
                        .call(&chunks, "append", Args::new([line_break.clone()]))
                        .await?;
                }
            } else {
                break;
            }
        }
        let trailing = list(vec![]);
        if contains(world, &list(vec![Val::None, Val::Bool(true)]), &chomping).await? {
            world
                .call(&chunks, "append", Args::new([line_break.clone()]))
                .await?;
        }
        if matches!(chomping.clone(), Val::Bool(true)) {
            world
                .call(&chunks, "extend", Args::new([breaks.clone()]))
                .await?;
        } else if contains(world, &list(vec![Val::None, Val::Bool(false)]), &chomping).await? {
            world
                .call(&trailing, "extend", Args::new([breaks.clone()]))
                .await?;
        }
        let token = world
            .call(
                &world.look_up("ruamel.yaml.scanner:tokens").await?,
                "ScalarToken",
                Args::new([
                    world
                        .call(&text(""), "join", Args::new([chunks.clone()]))
                        .await?,
                    Val::Bool(false),
                    start_mark.clone(),
                    end_mark.clone(),
                    style.clone(),
                ]),
            )
            .await?;
        let mut comment_handler = Val::None;
        if !world.get(&this, "loader").await?.is_none() {
            comment_handler = call(
                world,
                "builtins:getattr",
                Args::new([
                    world.get(&this, "loader").await?,
                    text("comment_handling"),
                    Val::Bool(false),
                ]),
            )
            .await?;
            if comment_handler.is_none() {
                if !block_scalar_comment.is_none() {
                    world
                        .call(
                            &token,
                            "add_pre_comments",
                            Args::new([list(vec![block_scalar_comment.clone()])]),
                        )
                        .await?;
                }
            }
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([trailing.clone()])).await?,
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            if !world.get(&this, "loader").await?.is_none() {
                comment_handler = call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        world.get(&this, "loader").await?,
                        text("comment_handling"),
                        Val::None,
                    ]),
                )
                .await?;
                if !comment_handler.is_none() {
                    let mut line = op(
                        world,
                        Op::Sub,
                        &world.get(&end_mark, "line").await?,
                        &call(world, "builtins:len", Args::new([trailing.clone()])).await?,
                    )
                    .await?;
                    let mut each_10 = Each::of(world, &trailing).await?;
                    while let Some(thing_11) = each_10.next(world).await? {
                        let x = thing_11;
                        if !(equal(world, &item(world, &x, &Val::Int(-1)).await?, &text("\n"))
                            .await?)
                        {
                            return Err(raised(
                                world,
                                &call(world, "builtins:AssertionError", Args::default()).await?,
                            )
                            .await);
                        }
                        world
                            .call(
                                &world.get(&this, "comments").await?,
                                "add_blank_line",
                                Args::new([x.clone(), Val::Int(0), line.clone()]),
                            )
                            .await?;
                        line = change(world, Op::Add, &line, &Val::Int(1)).await?;
                    }
                }
            }
            let mut comment = world
                .call(&this, "scan_to_next_token", Args::default())
                .await?;
            while world.is_true(&comment).await? {
                world
                    .call(
                        &trailing,
                        "append",
                        Args::new([op(
                            world,
                            Op::Add,
                            &op(
                                world,
                                Op::Mul,
                                &text(" "),
                                &world
                                    .get(&item(world, &comment, &Val::Int(1)).await?, "column")
                                    .await?,
                            )
                            .await?,
                            &item(world, &comment, &Val::Int(0)).await?,
                        )
                        .await?]),
                    )
                    .await?;
                comment = world
                    .call(&this, "scan_to_next_token", Args::default())
                    .await?;
            }
            if !world.get(&this, "loader").await?.is_none() {
                comment_handler = call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        world.get(&this, "loader").await?,
                        text("comment_handling"),
                        Val::Bool(false),
                    ]),
                )
                .await?;
                if comment_handler.is_none() {
                    let comment_end_mark = world
                        .call(
                            &world.get(&this, "reader").await?,
                            "get_mark",
                            Args::default(),
                        )
                        .await?;
                    comment = world
                        .call(
                            &world.look_up("ruamel.yaml.scanner:tokens").await?,
                            "CommentToken",
                            Args::new([
                                world
                                    .call(&text(""), "join", Args::new([trailing.clone()]))
                                    .await?,
                                end_mark.clone(),
                                comment_end_mark.clone(),
                            ]),
                        )
                        .await?;
                    world
                        .call(&token, "add_post_comment", Args::new([comment.clone()]))
                        .await?;
                }
            }
        }
        Ok(token.clone())
    })
}

/// `ruamel.yaml.scanner:Scanner.scan_block_scalar_indicators`
fn scanner_scan_block_scalar_indicators(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let start_mark = locals.take("start_mark");
        let srp = world.get(&this, "reader.peek").await?;
        let mut chomping = Val::None;
        let mut increment = Val::None;
        let mut ch = world.call(&srp, "__call__", Args::default()).await?;
        if contains(world, &text("+-"), &ch).await? {
            if equal(world, &ch, &text("+")).await? {
                chomping = Val::Bool(true);
            } else {
                chomping = Val::Bool(false);
            }
            world
                .call(
                    &world.get(&this, "reader").await?,
                    "forward",
                    Args::default(),
                )
                .await?;
            ch = world.call(&srp, "__call__", Args::default()).await?;
            if contains(world, &text("0123456789"), &ch).await? {
                increment = call(world, "builtins:int", Args::new([ch.clone()])).await?;
                if equal(world, &increment, &Val::Int(0)).await? {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "ruamel.yaml.scanner:ScannerError",
                            Args::new([
                                text("while scanning a block scalar"),
                                start_mark.clone(),
                                text(
                                    "expected indentation indicator in the range 1-9, but found 0",
                                ),
                                world
                                    .call(
                                        &world.get(&this, "reader").await?,
                                        "get_mark",
                                        Args::default(),
                                    )
                                    .await?,
                            ]),
                        )
                        .await?,
                    )
                    .await);
                }
                world
                    .call(
                        &world.get(&this, "reader").await?,
                        "forward",
                        Args::default(),
                    )
                    .await?;
            }
        } else if contains(world, &text("0123456789"), &ch).await? {
            increment = call(world, "builtins:int", Args::new([ch.clone()])).await?;
            if equal(world, &increment, &Val::Int(0)).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "ruamel.yaml.scanner:ScannerError",
                        Args::new([
                            text("while scanning a block scalar"),
                            start_mark.clone(),
                            text("expected indentation indicator in the range 1-9, but found 0"),
                            world
                                .call(
                                    &world.get(&this, "reader").await?,
                                    "get_mark",
                                    Args::default(),
                                )
                                .await?,
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            world
                .call(
                    &world.get(&this, "reader").await?,
                    "forward",
                    Args::default(),
                )
                .await?;
            ch = world.call(&srp, "__call__", Args::default()).await?;
            if contains(world, &text("+-"), &ch).await? {
                if equal(world, &ch, &text("+")).await? {
                    chomping = Val::Bool(true);
                } else {
                    chomping = Val::Bool(false);
                }
                world
                    .call(
                        &world.get(&this, "reader").await?,
                        "forward",
                        Args::default(),
                    )
                    .await?;
            }
        }
        ch = world.call(&srp, "__call__", Args::default()).await?;
        if !contains(world, &text("\u{0} \r\n\u{85}\u{2028}\u{2029}"), &ch).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.scanner:ScannerError",
                    Args::new([
                        text("while scanning a block scalar"),
                        start_mark.clone(),
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str(
                                "expected chomping or indentation indicators, but found ",
                            );
                            shown_1 += &shown(world, &ch, 'r', "").await?;
                            Val::from(shown_1)
                        },
                        world
                            .call(
                                &world.get(&this, "reader").await?,
                                "get_mark",
                                Args::default(),
                            )
                            .await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::tuple([chomping.clone(), increment.clone()]))
    })
}

/// `ruamel.yaml.scanner:Scanner.scan_block_scalar_ignored_line`
fn scanner_scan_block_scalar_ignored_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let start_mark = locals.take("start_mark");
        let srp = world.get(&this, "reader.peek").await?;
        let srf = world.get(&this, "reader.forward").await?;
        let mut prefix = text("");
        let mut comment = Val::None;
        while equal(
            world,
            &world.call(&srp, "__call__", Args::default()).await?,
            &text(" "),
        )
        .await?
        {
            prefix = change(
                world,
                Op::Add,
                &prefix,
                &world.call(&srp, "__call__", Args::default()).await?,
            )
            .await?;
            world.call(&srf, "__call__", Args::default()).await?;
        }
        if equal(
            world,
            &world.call(&srp, "__call__", Args::default()).await?,
            &text("#"),
        )
        .await?
        {
            comment = prefix.clone();
            while !contains(
                world,
                &world.look_up("ruamel.yaml.scanner:_THE_END").await?,
                &world.call(&srp, "__call__", Args::default()).await?,
            )
            .await?
            {
                comment = change(
                    world,
                    Op::Add,
                    &comment,
                    &world.call(&srp, "__call__", Args::default()).await?,
                )
                .await?;
                world.call(&srf, "__call__", Args::default()).await?;
            }
        }
        let ch = world.call(&srp, "__call__", Args::default()).await?;
        if !contains(
            world,
            &world.look_up("ruamel.yaml.scanner:_THE_END").await?,
            &ch,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.scanner:ScannerError",
                    Args::new([
                        text("while scanning a block scalar"),
                        start_mark.clone(),
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("expected a comment or a line break, but found ");
                            shown_1 += &shown(world, &ch, 'r', "").await?;
                            Val::from(shown_1)
                        },
                        world
                            .call(
                                &world.get(&this, "reader").await?,
                                "get_mark",
                                Args::default(),
                            )
                            .await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(&this, "scan_line_break", Args::default())
            .await?;
        Ok(comment.clone())
    })
}

/// `ruamel.yaml.scanner:Scanner.scan_block_scalar_indentation`
fn scanner_scan_block_scalar_indentation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let srp = world.get(&this, "reader.peek").await?;
        let srf = world.get(&this, "reader.forward").await?;
        let chunks = list(vec![]);
        let mut first_indent = Val::Int(-1);
        let mut max_indent = Val::Int(0);
        let mut end_mark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        while contains(
            world,
            &text(" \r\n\u{85}\u{2028}\u{2029}"),
            &world.call(&srp, "__call__", Args::default()).await?,
        )
        .await?
        {
            if !equal(
                world,
                &world.call(&srp, "__call__", Args::default()).await?,
                &text(" "),
            )
            .await?
            {
                if ordered(
                    world,
                    &first_indent,
                    &Val::Int(0),
                    std::cmp::Ordering::is_lt,
                )
                .await?
                {
                    first_indent = world.get(&this, "reader.column").await?;
                }
                world
                    .call(
                        &chunks,
                        "append",
                        Args::new([world
                            .call(&this, "scan_line_break", Args::default())
                            .await?]),
                    )
                    .await?;
                end_mark = world
                    .call(
                        &world.get(&this, "reader").await?,
                        "get_mark",
                        Args::default(),
                    )
                    .await?;
            } else {
                world.call(&srf, "__call__", Args::default()).await?;
                if ordered(
                    world,
                    &world.get(&this, "reader.column").await?,
                    &max_indent,
                    std::cmp::Ordering::is_gt,
                )
                .await?
                {
                    max_indent = world.get(&this, "reader.column").await?;
                }
            }
        }
        if (ordered(
            world,
            &first_indent,
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?)
            && (ordered(world, &max_indent, &first_indent, std::cmp::Ordering::is_gt).await?)
        {
            let start_mark = world
                .call(
                    &world.get(&this, "reader").await?,
                    "get_mark",
                    Args::default(),
                )
                .await?;
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.scanner:ScannerError",
                    Args::new([
                        text("more indented follow up line than first in a block scalar"),
                        start_mark.clone(),
                    ]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::tuple([
            chunks.clone(),
            max_indent.clone(),
            end_mark.clone(),
        ]))
    })
}

/// `ruamel.yaml.scanner:Scanner.scan_block_scalar_breaks`
fn scanner_scan_block_scalar_breaks(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let indent = locals.take("indent");
        let chunks = list(vec![]);
        let srp = world.get(&this, "reader.peek").await?;
        let srf = world.get(&this, "reader.forward").await?;
        let mut end_mark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        while (ordered(
            world,
            &world.get(&this, "reader.column").await?,
            &indent,
            std::cmp::Ordering::is_lt,
        )
        .await?)
            && (equal(
                world,
                &world.call(&srp, "__call__", Args::default()).await?,
                &text(" "),
            )
            .await?)
        {
            world.call(&srf, "__call__", Args::default()).await?;
        }
        while contains(
            world,
            &text("\r\n\u{85}\u{2028}\u{2029}"),
            &world.call(&srp, "__call__", Args::default()).await?,
        )
        .await?
        {
            world
                .call(
                    &chunks,
                    "append",
                    Args::new([world
                        .call(&this, "scan_line_break", Args::default())
                        .await?]),
                )
                .await?;
            end_mark = world
                .call(
                    &world.get(&this, "reader").await?,
                    "get_mark",
                    Args::default(),
                )
                .await?;
            while (ordered(
                world,
                &world.get(&this, "reader.column").await?,
                &indent,
                std::cmp::Ordering::is_lt,
            )
            .await?)
                && (equal(
                    world,
                    &world.call(&srp, "__call__", Args::default()).await?,
                    &text(" "),
                )
                .await?)
            {
                world.call(&srf, "__call__", Args::default()).await?;
            }
        }
        Ok(Val::tuple([chunks.clone(), end_mark.clone()]))
    })
}

/// `ruamel.yaml.scanner:Scanner.scan_flow_scalar`
fn scanner_scan_flow_scalar(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let style = locals.take("style");
        let mut double = Val::None;
        if equal(world, &style, &text("\"")).await? {
            double = Val::Bool(true);
        } else {
            double = Val::Bool(false);
        }
        let srp = world.get(&this, "reader.peek").await?;
        let chunks = list(vec![]);
        let start_mark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        let quote = world.call(&srp, "__call__", Args::default()).await?;
        world
            .call(
                &world.get(&this, "reader").await?,
                "forward",
                Args::default(),
            )
            .await?;
        world
            .call(
                &chunks,
                "extend",
                Args::new([world
                    .call(
                        &this,
                        "scan_flow_scalar_non_spaces",
                        Args::new([double.clone(), start_mark.clone()]),
                    )
                    .await?]),
            )
            .await?;
        while !equal(
            world,
            &world.call(&srp, "__call__", Args::default()).await?,
            &quote,
        )
        .await?
        {
            world
                .call(
                    &chunks,
                    "extend",
                    Args::new([world
                        .call(
                            &this,
                            "scan_flow_scalar_spaces",
                            Args::new([double.clone(), start_mark.clone()]),
                        )
                        .await?]),
                )
                .await?;
            world
                .call(
                    &chunks,
                    "extend",
                    Args::new([world
                        .call(
                            &this,
                            "scan_flow_scalar_non_spaces",
                            Args::new([double.clone(), start_mark.clone()]),
                        )
                        .await?]),
                )
                .await?;
        }
        world
            .call(
                &world.get(&this, "reader").await?,
                "forward",
                Args::default(),
            )
            .await?;
        let end_mark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        world
            .call(
                &world.look_up("ruamel.yaml.scanner:tokens").await?,
                "ScalarToken",
                Args::new([
                    world
                        .call(&text(""), "join", Args::new([chunks.clone()]))
                        .await?,
                    Val::Bool(false),
                    start_mark.clone(),
                    end_mark.clone(),
                    style.clone(),
                ]),
            )
            .await
    })
}

/// `ruamel.yaml.scanner:Scanner.scan_flow_scalar_non_spaces`
fn scanner_scan_flow_scalar_non_spaces(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let double = locals.take("double");
        let start_mark = locals.take("start_mark");
        let chunks = list(vec![]);
        let srp = world.get(&this, "reader.peek").await?;
        let srf = world.get(&this, "reader.forward").await?;
        let mut k = Val::None;
        let mut code_ = Val::None;
        loop {
            let mut length = Val::Int(0);
            while !contains(
                world,
                &text(" \n'\"\\\u{0}\t\r\u{85}\u{2028}\u{2029}"),
                &world
                    .call(&srp, "__call__", Args::new([length.clone()]))
                    .await?,
            )
            .await?
            {
                length = change(world, Op::Add, &length, &Val::Int(1)).await?;
            }
            if !equal(world, &length, &Val::Int(0)).await? {
                world
                    .call(
                        &chunks,
                        "append",
                        Args::new([world
                            .call(
                                &world.get(&this, "reader").await?,
                                "prefix",
                                Args::new([length.clone()]),
                            )
                            .await?]),
                    )
                    .await?;
                world
                    .call(&srf, "__call__", Args::new([length.clone()]))
                    .await?;
            }
            let mut ch = world.call(&srp, "__call__", Args::default()).await?;
            if !world.is_true(&double).await?
                && (equal(world, &ch, &text("'")).await?)
                && (equal(
                    world,
                    &world
                        .call(&srp, "__call__", Args::new([Val::Int(1)]))
                        .await?,
                    &text("'"),
                )
                .await?)
            {
                world
                    .call(&chunks, "append", Args::new([text("'")]))
                    .await?;
                world
                    .call(&srf, "__call__", Args::new([Val::Int(2)]))
                    .await?;
            } else if (world.is_true(&double).await? && (equal(world, &ch, &text("'")).await?))
                || (!world.is_true(&double).await? && (contains(world, &text("\"\\"), &ch).await?))
            {
                world
                    .call(&chunks, "append", Args::new([ch.clone()]))
                    .await?;
                world.call(&srf, "__call__", Args::default()).await?;
            } else if world.is_true(&double).await? && (equal(world, &ch, &text("\\")).await?) {
                world.call(&srf, "__call__", Args::default()).await?;
                ch = world.call(&srp, "__call__", Args::default()).await?;
                if contains(world, &world.get(&this, "ESCAPE_REPLACEMENTS").await?, &ch).await? {
                    world
                        .call(
                            &chunks,
                            "append",
                            Args::new([item(
                                world,
                                &world.get(&this, "ESCAPE_REPLACEMENTS").await?,
                                &ch,
                            )
                            .await?]),
                        )
                        .await?;
                    world.call(&srf, "__call__", Args::default()).await?;
                } else if contains(world, &world.get(&this, "ESCAPE_CODES").await?, &ch).await? {
                    length = item(world, &world.get(&this, "ESCAPE_CODES").await?, &ch).await?;
                    world.call(&srf, "__call__", Args::default()).await?;
                    let mut each_1 = Each::of(
                        world,
                        &call(world, "builtins:range", Args::new([length.clone()])).await?,
                    )
                    .await?;
                    while let Some(thing_2) = each_1.next(world).await? {
                        k = thing_2;
                        if !contains(
                            world,
                            &text("0123456789ABCDEFabcdef"),
                            &world.call(&srp, "__call__", Args::new([k.clone()])).await?,
                        )
                        .await?
                        {
                            return Err(raised(
                                world,
                                &call(
                                    world,
                                    "ruamel.yaml.scanner:ScannerError",
                                    Args::new([
                                        text("while scanning a double-quoted scalar"),
                                        start_mark.clone(),
                                        {
                                            let mut shown_3 = String::new();
                                            shown_3.push_str("expected escape sequence of ");
                                            shown_3 += &shown(world, &length, ' ', "d").await?;
                                            shown_3.push_str(" hexdecimal numbers, but found ");
                                            shown_3 += &shown(
                                                world,
                                                &world
                                                    .call(&srp, "__call__", Args::new([k.clone()]))
                                                    .await?,
                                                'r',
                                                "",
                                            )
                                            .await?;
                                            Val::from(shown_3)
                                        },
                                        world
                                            .call(
                                                &world.get(&this, "reader").await?,
                                                "get_mark",
                                                Args::default(),
                                            )
                                            .await?,
                                    ]),
                                )
                                .await?,
                            )
                            .await);
                        }
                    }
                    code_ = call(
                        world,
                        "builtins:int",
                        Args::new([
                            world
                                .call(
                                    &world.get(&this, "reader").await?,
                                    "prefix",
                                    Args::new([length.clone()]),
                                )
                                .await?,
                            Val::Int(16),
                        ]),
                    )
                    .await?;
                    world
                        .call(
                            &chunks,
                            "append",
                            Args::new([
                                call(world, "builtins:chr", Args::new([code_.clone()])).await?
                            ]),
                        )
                        .await?;
                    world
                        .call(&srf, "__call__", Args::new([length.clone()]))
                        .await?;
                } else if contains(world, &text("\n\r\u{85}\u{2028}\u{2029}"), &ch).await? {
                    world
                        .call(&this, "scan_line_break", Args::default())
                        .await?;
                    world
                        .call(
                            &chunks,
                            "extend",
                            Args::new([world
                                .call(
                                    &this,
                                    "scan_flow_scalar_breaks",
                                    Args::new([double.clone(), start_mark.clone()]),
                                )
                                .await?]),
                        )
                        .await?;
                } else {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "ruamel.yaml.scanner:ScannerError",
                            Args::new([
                                text("while scanning a double-quoted scalar"),
                                start_mark.clone(),
                                {
                                    let mut shown_4 = String::new();
                                    shown_4.push_str("found unknown escape character ");
                                    shown_4 += &shown(world, &ch, 'r', "").await?;
                                    Val::from(shown_4)
                                },
                                world
                                    .call(
                                        &world.get(&this, "reader").await?,
                                        "get_mark",
                                        Args::default(),
                                    )
                                    .await?,
                            ]),
                        )
                        .await?,
                    )
                    .await);
                }
            } else {
                return Ok(chunks.clone());
            }
        }
    })
}

/// `ruamel.yaml.scanner:Scanner.scan_flow_scalar_spaces`
fn scanner_scan_flow_scalar_spaces(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let double = locals.take("double");
        let start_mark = locals.take("start_mark");
        let srp = world.get(&this, "reader.peek").await?;
        let chunks = list(vec![]);
        let mut length = Val::Int(0);
        while contains(
            world,
            &text(" \t"),
            &world
                .call(&srp, "__call__", Args::new([length.clone()]))
                .await?,
        )
        .await?
        {
            length = change(world, Op::Add, &length, &Val::Int(1)).await?;
        }
        let whitespaces = world
            .call(
                &world.get(&this, "reader").await?,
                "prefix",
                Args::new([length.clone()]),
            )
            .await?;
        world
            .call(
                &world.get(&this, "reader").await?,
                "forward",
                Args::new([length.clone()]),
            )
            .await?;
        let ch = world.call(&srp, "__call__", Args::default()).await?;
        if equal(world, &ch, &text("\u{0}")).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.scanner:ScannerError",
                    Args::new([
                        text("while scanning a quoted scalar"),
                        start_mark.clone(),
                        text("found unexpected end of stream"),
                        world
                            .call(
                                &world.get(&this, "reader").await?,
                                "get_mark",
                                Args::default(),
                            )
                            .await?,
                    ]),
                )
                .await?,
            )
            .await);
        } else if contains(world, &text("\r\n\u{85}\u{2028}\u{2029}"), &ch).await? {
            let line_break = world
                .call(&this, "scan_line_break", Args::default())
                .await?;
            let breaks = world
                .call(
                    &this,
                    "scan_flow_scalar_breaks",
                    Args::new([double.clone(), start_mark.clone()]),
                )
                .await?;
            if !equal(world, &line_break, &text("\n")).await? {
                world
                    .call(&chunks, "append", Args::new([line_break.clone()]))
                    .await?;
            } else if !world.is_true(&breaks).await? {
                world
                    .call(&chunks, "append", Args::new([text(" ")]))
                    .await?;
            }
            world
                .call(&chunks, "extend", Args::new([breaks.clone()]))
                .await?;
        } else {
            world
                .call(&chunks, "append", Args::new([whitespaces.clone()]))
                .await?;
        }
        Ok(chunks.clone())
    })
}

/// `ruamel.yaml.scanner:Scanner.scan_flow_scalar_breaks`
fn scanner_scan_flow_scalar_breaks(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let start_mark = locals.take("start_mark");
        let chunks = list(vec![]);
        let srp = world.get(&this, "reader.peek").await?;
        let srf = world.get(&this, "reader.forward").await?;
        loop {
            let prefix = world
                .call(
                    &world.get(&this, "reader").await?,
                    "prefix",
                    Args::new([Val::Int(3)]),
                )
                .await?;
            if ((equal(world, &prefix, &text("---")).await?)
                || (equal(world, &prefix, &text("...")).await?))
                && (contains(
                    world,
                    &world
                        .look_up("ruamel.yaml.scanner:_THE_END_SPACE_TAB")
                        .await?,
                    &world
                        .call(&srp, "__call__", Args::new([Val::Int(3)]))
                        .await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "ruamel.yaml.scanner:ScannerError",
                        Args::new([
                            text("while scanning a quoted scalar"),
                            start_mark.clone(),
                            text("found unexpected document separator"),
                            world
                                .call(
                                    &world.get(&this, "reader").await?,
                                    "get_mark",
                                    Args::default(),
                                )
                                .await?,
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            while contains(
                world,
                &text(" \t"),
                &world.call(&srp, "__call__", Args::default()).await?,
            )
            .await?
            {
                world.call(&srf, "__call__", Args::default()).await?;
            }
            if contains(
                world,
                &text("\r\n\u{85}\u{2028}\u{2029}"),
                &world.call(&srp, "__call__", Args::default()).await?,
            )
            .await?
            {
                world
                    .call(
                        &chunks,
                        "append",
                        Args::new([world
                            .call(&this, "scan_line_break", Args::default())
                            .await?]),
                    )
                    .await?;
            } else {
                return Ok(chunks.clone());
            }
        }
    })
}

/// `ruamel.yaml.scanner:Scanner.scan_plain`
fn scanner_scan_plain(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let srp = world.get(&this, "reader.peek").await?;
        let srf = world.get(&this, "reader.forward").await?;
        let chunks = list(vec![]);
        let start_mark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        let mut end_mark = start_mark.clone();
        let indent = op(
            world,
            Op::Add,
            &world.get(&this, "indent").await?,
            &Val::Int(1),
        )
        .await?;
        let mut spaces = list(vec![]);
        let mut ch = Val::None;
        loop {
            let mut length = Val::Int(0);
            if equal(
                world,
                &world.call(&srp, "__call__", Args::default()).await?,
                &text("#"),
            )
            .await?
            {
                break;
            }
            loop {
                ch = world
                    .call(&srp, "__call__", Args::new([length.clone()]))
                    .await?;
                if false
                    && (equal(world, &ch, &text(":")).await?)
                    && (equal(
                        world,
                        &world
                            .call(
                                &srp,
                                "__call__",
                                Args::new([op(world, Op::Add, &length, &Val::Int(1)).await?]),
                            )
                            .await?,
                        &text(","),
                    )
                    .await?)
                {
                    break;
                } else if (equal(world, &ch, &text(":")).await?)
                    && (!contains(
                        world,
                        &world
                            .look_up("ruamel.yaml.scanner:_THE_END_SPACE_TAB")
                            .await?,
                        &world
                            .call(
                                &srp,
                                "__call__",
                                Args::new([op(world, Op::Add, &length, &Val::Int(1)).await?]),
                            )
                            .await?,
                    )
                    .await?)
                {
                } else if (equal(world, &ch, &text("?")).await?)
                    && (!equal(
                        world,
                        &world.get(&this, "scanner_processing_version").await?,
                        &Val::tuple([Val::Int(1), Val::Int(1)]),
                    )
                    .await?)
                {
                } else if (contains(
                    world,
                    &world
                        .look_up("ruamel.yaml.scanner:_THE_END_SPACE_TAB")
                        .await?,
                    &ch,
                )
                .await?)
                    || (!(world
                        .is_true(&world.get(&this, "flow_level").await?)
                        .await?)
                        && (equal(world, &ch, &text(":")).await?)
                        && (contains(
                            world,
                            &world
                                .look_up("ruamel.yaml.scanner:_THE_END_SPACE_TAB")
                                .await?,
                            &world
                                .call(
                                    &srp,
                                    "__call__",
                                    Args::new([op(world, Op::Add, &length, &Val::Int(1)).await?]),
                                )
                                .await?,
                        )
                        .await?))
                    || (world
                        .is_true(&world.get(&this, "flow_level").await?)
                        .await?
                        && (contains(world, &text(",:?[]{}"), &ch).await?))
                {
                    break;
                }
                length = change(world, Op::Add, &length, &Val::Int(1)).await?;
            }
            if world
                .is_true(&world.get(&this, "flow_level").await?)
                .await?
                && (equal(world, &ch, &text(":")).await?)
                && (!contains(
                    world,
                    &text("\u{0} \t\r\n\u{85}\u{2028}\u{2029},[]{}"),
                    &world
                        .call(
                            &srp,
                            "__call__",
                            Args::new([op(world, Op::Add, &length, &Val::Int(1)).await?]),
                        )
                        .await?,
                )
                .await?)
            {
                world
                    .call(&srf, "__call__", Args::new([length.clone()]))
                    .await?;
                return Err(raised(world, &call(world, "ruamel.yaml.scanner:ScannerError", Args::new([text("while scanning a plain scalar"), start_mark.clone(), text("found unexpected ':'"), world.call(&world.get(&this, "reader").await?, "get_mark", Args::default()).await?, text("Please check http://pyyaml.org/wiki/YAMLColonInFlowContext for details.")])).await?).await);
            }
            if equal(world, &length, &Val::Int(0)).await? {
                break;
            }
            world
                .set(&this, "allow_simple_key", Val::Bool(false))
                .await?;
            world
                .call(&chunks, "extend", Args::new([spaces.clone()]))
                .await?;
            world
                .call(
                    &chunks,
                    "append",
                    Args::new([world
                        .call(
                            &world.get(&this, "reader").await?,
                            "prefix",
                            Args::new([length.clone()]),
                        )
                        .await?]),
                )
                .await?;
            world
                .call(&srf, "__call__", Args::new([length.clone()]))
                .await?;
            end_mark = world
                .call(
                    &world.get(&this, "reader").await?,
                    "get_mark",
                    Args::default(),
                )
                .await?;
            spaces = world
                .call(
                    &this,
                    "scan_plain_spaces",
                    Args::new([indent.clone(), start_mark.clone()]),
                )
                .await?;
            if !world.is_true(&spaces).await?
                || (equal(
                    world,
                    &world.call(&srp, "__call__", Args::default()).await?,
                    &text("#"),
                )
                .await?)
                || (!(world
                    .is_true(&world.get(&this, "flow_level").await?)
                    .await?)
                    && (ordered(
                        world,
                        &world.get(&this, "reader.column").await?,
                        &indent,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?))
            {
                break;
            }
        }
        let token = world
            .call(
                &world.look_up("ruamel.yaml.scanner:tokens").await?,
                "ScalarToken",
                Args::new([
                    world
                        .call(&text(""), "join", Args::new([chunks.clone()]))
                        .await?,
                    Val::Bool(true),
                    start_mark.clone(),
                    end_mark.clone(),
                ]),
            )
            .await?;
        if !world.get(&this, "loader").await?.is_none() {
            let comment_handler = call(
                world,
                "builtins:getattr",
                Args::new([
                    world.get(&this, "loader").await?,
                    text("comment_handling"),
                    Val::Bool(false),
                ]),
            )
            .await?;
            if comment_handler.is_none() {
                if world.is_true(&spaces).await?
                    && (equal(
                        world,
                        &item(world, &spaces, &Val::Int(0)).await?,
                        &text("\n"),
                    )
                    .await?)
                {
                    let comment = world
                        .call(
                            &world.look_up("ruamel.yaml.scanner:tokens").await?,
                            "CommentToken",
                            Args::new([
                                op(
                                    world,
                                    Op::Add,
                                    &world
                                        .call(&text(""), "join", Args::new([spaces.clone()]))
                                        .await?,
                                    &text("\n"),
                                )
                                .await?,
                                start_mark.clone(),
                                end_mark.clone(),
                            ]),
                        )
                        .await?;
                    world
                        .call(&token, "add_post_comment", Args::new([comment.clone()]))
                        .await?;
                }
            } else if !matches!(comment_handler.clone(), Val::Bool(false)) {
                let mut line = op(
                    world,
                    Op::Add,
                    &world.get(&start_mark, "line").await?,
                    &Val::Int(1),
                )
                .await?;
                let mut each_1 = Each::of(world, &spaces).await?;
                while let Some(thing_2) = each_1.next(world).await? {
                    ch = thing_2;
                    if equal(world, &ch, &text("\n")).await? {
                        world
                            .call(
                                &world.get(&this, "comments").await?,
                                "add_blank_line",
                                Args::new([text("\n"), Val::Int(0), line.clone()]),
                            )
                            .await?;
                        line = change(world, Op::Add, &line, &Val::Int(1)).await?;
                    }
                }
            }
        }
        Ok(token.clone())
    })
}

/// `ruamel.yaml.scanner:Scanner.scan_plain_spaces`
fn scanner_scan_plain_spaces(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let srp = world.get(&this, "reader.peek").await?;
        let srf = world.get(&this, "reader.forward").await?;
        let chunks = list(vec![]);
        let mut length = Val::Int(0);
        while contains(
            world,
            &text(" "),
            &world
                .call(&srp, "__call__", Args::new([length.clone()]))
                .await?,
        )
        .await?
        {
            length = change(world, Op::Add, &length, &Val::Int(1)).await?;
        }
        let whitespaces = world
            .call(
                &world.get(&this, "reader").await?,
                "prefix",
                Args::new([length.clone()]),
            )
            .await?;
        world
            .call(
                &world.get(&this, "reader").await?,
                "forward",
                Args::new([length.clone()]),
            )
            .await?;
        let ch = world.call(&srp, "__call__", Args::default()).await?;
        if contains(world, &text("\r\n\u{85}\u{2028}\u{2029}"), &ch).await? {
            let line_break = world
                .call(&this, "scan_line_break", Args::default())
                .await?;
            world
                .set(&this, "allow_simple_key", Val::Bool(true))
                .await?;
            let mut prefix = world
                .call(
                    &world.get(&this, "reader").await?,
                    "prefix",
                    Args::new([Val::Int(3)]),
                )
                .await?;
            if ((equal(world, &prefix, &text("---")).await?)
                || (equal(world, &prefix, &text("...")).await?))
                && (contains(
                    world,
                    &world
                        .look_up("ruamel.yaml.scanner:_THE_END_SPACE_TAB")
                        .await?,
                    &world
                        .call(&srp, "__call__", Args::new([Val::Int(3)]))
                        .await?,
                )
                .await?)
            {
                return Ok(Val::None);
            }
            let breaks = list(vec![]);
            while contains(
                world,
                &text(" \r\n\u{85}\u{2028}\u{2029}"),
                &world.call(&srp, "__call__", Args::default()).await?,
            )
            .await?
            {
                if equal(
                    world,
                    &world.call(&srp, "__call__", Args::default()).await?,
                    &text(" "),
                )
                .await?
                {
                    world.call(&srf, "__call__", Args::default()).await?;
                } else {
                    world
                        .call(
                            &breaks,
                            "append",
                            Args::new([world
                                .call(&this, "scan_line_break", Args::default())
                                .await?]),
                        )
                        .await?;
                    prefix = world
                        .call(
                            &world.get(&this, "reader").await?,
                            "prefix",
                            Args::new([Val::Int(3)]),
                        )
                        .await?;
                    if ((equal(world, &prefix, &text("---")).await?)
                        || (equal(world, &prefix, &text("...")).await?))
                        && (contains(
                            world,
                            &world
                                .look_up("ruamel.yaml.scanner:_THE_END_SPACE_TAB")
                                .await?,
                            &world
                                .call(&srp, "__call__", Args::new([Val::Int(3)]))
                                .await?,
                        )
                        .await?)
                    {
                        return Ok(Val::None);
                    }
                }
            }
            if !equal(world, &line_break, &text("\n")).await? {
                world
                    .call(&chunks, "append", Args::new([line_break.clone()]))
                    .await?;
            } else if !world.is_true(&breaks).await? {
                world
                    .call(&chunks, "append", Args::new([text(" ")]))
                    .await?;
            }
            world
                .call(&chunks, "extend", Args::new([breaks.clone()]))
                .await?;
        } else if world.is_true(&whitespaces).await? {
            world
                .call(&chunks, "append", Args::new([whitespaces.clone()]))
                .await?;
        }
        Ok(chunks.clone())
    })
}

/// `ruamel.yaml.scanner:Scanner.scan_tag_handle`
fn scanner_scan_tag_handle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let start_mark = locals.take("start_mark");
        let srp = world.get(&this, "reader.peek").await?;
        let mut ch = world.call(&srp, "__call__", Args::default()).await?;
        if !equal(world, &ch, &text("!")).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.scanner:ScannerError",
                    Args::new([
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("while scanning an ");
                            shown_1 += &shown(world, &name, 's', "").await?;
                            Val::from(shown_1)
                        },
                        start_mark.clone(),
                        {
                            let mut shown_2 = String::new();
                            shown_2.push_str("expected '!', but found ");
                            shown_2 += &shown(world, &ch, 'r', "").await?;
                            Val::from(shown_2)
                        },
                        world
                            .call(
                                &world.get(&this, "reader").await?,
                                "get_mark",
                                Args::default(),
                            )
                            .await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        let mut length = Val::Int(1);
        ch = world
            .call(&srp, "__call__", Args::new([length.clone()]))
            .await?;
        if !equal(world, &ch, &text(" ")).await? {
            while ('compare: {
                let side_5 = text("0");
                let side_3 = ch.clone();
                if !(ordered(world, &side_5, &side_3, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_4 = text("9");
                if !(ordered(world, &side_3, &side_4, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            }) || ('compare: {
                let side_8 = text("A");
                let side_6 = ch.clone();
                if !(ordered(world, &side_8, &side_6, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_7 = text("Z");
                if !(ordered(world, &side_6, &side_7, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            }) || ('compare: {
                let side_11 = text("a");
                let side_9 = ch.clone();
                if !(ordered(world, &side_11, &side_9, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_10 = text("z");
                if !(ordered(world, &side_9, &side_10, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            }) || (contains(world, &text("-_"), &ch).await?)
            {
                length = change(world, Op::Add, &length, &Val::Int(1)).await?;
                ch = world
                    .call(&srp, "__call__", Args::new([length.clone()]))
                    .await?;
            }
            if !equal(world, &ch, &text("!")).await? {
                world
                    .call(
                        &world.get(&this, "reader").await?,
                        "forward",
                        Args::new([length.clone()]),
                    )
                    .await?;
                return Err(raised(
                    world,
                    &call(
                        world,
                        "ruamel.yaml.scanner:ScannerError",
                        Args::new([
                            {
                                let mut shown_12 = String::new();
                                shown_12.push_str("while scanning an ");
                                shown_12 += &shown(world, &name, 's', "").await?;
                                Val::from(shown_12)
                            },
                            start_mark.clone(),
                            {
                                let mut shown_13 = String::new();
                                shown_13.push_str("expected '!' but found ");
                                shown_13 += &shown(world, &ch, 'r', "").await?;
                                Val::from(shown_13)
                            },
                            world
                                .call(
                                    &world.get(&this, "reader").await?,
                                    "get_mark",
                                    Args::default(),
                                )
                                .await?,
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            length = change(world, Op::Add, &length, &Val::Int(1)).await?;
        }
        let value = world
            .call(
                &world.get(&this, "reader").await?,
                "prefix",
                Args::new([length.clone()]),
            )
            .await?;
        world
            .call(
                &world.get(&this, "reader").await?,
                "forward",
                Args::new([length.clone()]),
            )
            .await?;
        Ok(value.clone())
    })
}

/// `ruamel.yaml.scanner:Scanner.scan_tag_uri`
fn scanner_scan_tag_uri(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let start_mark = locals.take("start_mark");
        let srp = world.get(&this, "reader.peek").await?;
        let chunks = list(vec![]);
        let mut length = Val::Int(0);
        let mut ch = world
            .call(&srp, "__call__", Args::new([length.clone()]))
            .await?;
        while ('compare: {
            let side_3 = text("0");
            let side_1 = ch.clone();
            if !(ordered(world, &side_3, &side_1, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_2 = text("9");
            if !(ordered(world, &side_1, &side_2, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            true
        }) || ('compare: {
            let side_6 = text("A");
            let side_4 = ch.clone();
            if !(ordered(world, &side_6, &side_4, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_5 = text("Z");
            if !(ordered(world, &side_4, &side_5, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            true
        }) || ('compare: {
            let side_9 = text("a");
            let side_7 = ch.clone();
            if !(ordered(world, &side_9, &side_7, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_8 = text("z");
            if !(ordered(world, &side_7, &side_8, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            true
        }) || (contains(world, &text("-;/?:@&=+$,_.!~*'()[]%"), &ch).await?)
            || ((ordered(
                world,
                &world.get(&this, "scanner_processing_version").await?,
                &Val::tuple([Val::Int(1), Val::Int(1)]),
                std::cmp::Ordering::is_gt,
            )
            .await?)
                && (equal(world, &ch, &text("#")).await?))
        {
            if equal(world, &ch, &text("%")).await? {
                world
                    .call(
                        &chunks,
                        "append",
                        Args::new([world
                            .call(
                                &world.get(&this, "reader").await?,
                                "prefix",
                                Args::new([length.clone()]),
                            )
                            .await?]),
                    )
                    .await?;
                world
                    .call(
                        &world.get(&this, "reader").await?,
                        "forward",
                        Args::new([length.clone()]),
                    )
                    .await?;
                length = Val::Int(0);
                world
                    .call(
                        &chunks,
                        "append",
                        Args::new([world
                            .call(
                                &this,
                                "scan_uri_escapes",
                                Args::new([name.clone(), start_mark.clone()]),
                            )
                            .await?]),
                    )
                    .await?;
            } else {
                length = change(world, Op::Add, &length, &Val::Int(1)).await?;
            }
            ch = world
                .call(&srp, "__call__", Args::new([length.clone()]))
                .await?;
        }
        if !equal(world, &length, &Val::Int(0)).await? {
            world
                .call(
                    &chunks,
                    "append",
                    Args::new([world
                        .call(
                            &world.get(&this, "reader").await?,
                            "prefix",
                            Args::new([length.clone()]),
                        )
                        .await?]),
                )
                .await?;
            world
                .call(
                    &world.get(&this, "reader").await?,
                    "forward",
                    Args::new([length.clone()]),
                )
                .await?;
            length = Val::Int(0);
        }
        if !world.is_true(&chunks).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.scanner:ScannerError",
                    Args::new([
                        {
                            let mut shown_10 = String::new();
                            shown_10.push_str("while parsing an ");
                            shown_10 += &shown(world, &name, 's', "").await?;
                            Val::from(shown_10)
                        },
                        start_mark.clone(),
                        {
                            let mut shown_11 = String::new();
                            shown_11.push_str("expected URI, but found ");
                            shown_11 += &shown(world, &ch, 'r', "").await?;
                            Val::from(shown_11)
                        },
                        world
                            .call(
                                &world.get(&this, "reader").await?,
                                "get_mark",
                                Args::default(),
                            )
                            .await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(&text(""), "join", Args::new([chunks.clone()]))
            .await
    })
}

/// `ruamel.yaml.scanner:Scanner.scan_uri_escapes`
fn scanner_scan_uri_escapes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let start_mark = locals.take("start_mark");
        let srp = world.get(&this, "reader.peek").await?;
        let srf = world.get(&this, "reader.forward").await?;
        let code_bytes = list(vec![]);
        let mark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        let mut k = Val::None;
        while equal(
            world,
            &world.call(&srp, "__call__", Args::default()).await?,
            &text("%"),
        )
        .await?
        {
            world.call(&srf, "__call__", Args::default()).await?;
            let mut each_1 = Each::of(
                world,
                &call(world, "builtins:range", Args::new([Val::Int(2)])).await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                k = thing_2;
                if !contains(
                    world,
                    &text("0123456789ABCDEFabcdef"),
                    &world.call(&srp, "__call__", Args::new([k.clone()])).await?,
                )
                .await?
                {
                    return Err(raised(world, &call(world, "ruamel.yaml.scanner:ScannerError", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("while scanning an ");
shown_3 += &shown(world, &name, 's', "").await?;
Val::from(shown_3) }, start_mark.clone(), { let mut shown_4 = String::new();
shown_4.push_str("expected URI escape sequence of 2 hexdecimal numbers, but found ");
shown_4 += &shown(world, &world.call(&srp, "__call__", Args::new([k.clone()])).await?, 'r', "").await?;
Val::from(shown_4) }, world.call(&world.get(&this, "reader").await?, "get_mark", Args::default()).await?])).await?).await);
                }
            }
            world
                .call(
                    &code_bytes,
                    "append",
                    Args::new([call(
                        world,
                        "builtins:int",
                        Args::new([
                            world
                                .call(
                                    &world.get(&this, "reader").await?,
                                    "prefix",
                                    Args::new([Val::Int(2)]),
                                )
                                .await?,
                            Val::Int(16),
                        ]),
                    )
                    .await?]),
                )
                .await?;
            world
                .call(&srf, "__call__", Args::new([Val::Int(2)]))
                .await?;
        }
        let mut value = Val::None;
        let mut done_5 = block(async {
            value = world
                .call(
                    &call(world, "builtins:bytes", Args::new([code_bytes.clone()])).await?,
                    "decode",
                    Args::new([text("utf-8")]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:UnicodeDecodeError")?).await? {
                let exc = Val::from(error_6.clone());
                done_5 = block(async {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "ruamel.yaml.scanner:ScannerError",
                            Args::new([
                                {
                                    let mut shown_7 = String::new();
                                    shown_7.push_str("while scanning an ");
                                    shown_7 += &shown(world, &name, 's', "").await?;
                                    Val::from(shown_7)
                                },
                                start_mark.clone(),
                                call(world, "builtins:str", Args::new([exc.clone()])).await?,
                                mark.clone(),
                            ]),
                        )
                        .await?,
                    )
                    .await);
                })
                .await;
            }
        }
        done_5?;
        Ok(value.clone())
    })
}

/// `ruamel.yaml.scanner:Scanner.scan_line_break`
fn scanner_scan_line_break(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let ch = world
            .call(&world.get(&this, "reader").await?, "peek", Args::default())
            .await?;
        if contains(world, &text("\r\n\u{85}"), &ch).await? {
            if equal(
                world,
                &world
                    .call(
                        &world.get(&this, "reader").await?,
                        "prefix",
                        Args::new([Val::Int(2)]),
                    )
                    .await?,
                &text("\r\n"),
            )
            .await?
            {
                world
                    .call(
                        &world.get(&this, "reader").await?,
                        "forward",
                        Args::new([Val::Int(2)]),
                    )
                    .await?;
            } else {
                world
                    .call(
                        &world.get(&this, "reader").await?,
                        "forward",
                        Args::default(),
                    )
                    .await?;
            }
            return Ok(text("\n"));
        } else if contains(world, &text("\u{2028}\u{2029}"), &ch).await? {
            world
                .call(
                    &world.get(&this, "reader").await?,
                    "forward",
                    Args::default(),
                )
                .await?;
            return Ok(ch.clone());
        }
        Ok(text(""))
    })
}

/// `ruamel.yaml.scanner:RoundTripScanner.check_token`
fn round_trip_scanner_check_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let choices = locals.take("choices");
        while world
            .is_true(
                &world
                    .call(&this, "need_more_tokens", Args::default())
                    .await?,
            )
            .await?
        {
            world
                .call(&this, "fetch_more_tokens", Args::default())
                .await?;
        }
        world
            .call(&this, "_gather_comments", Args::default())
            .await?;
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "tokens").await?]),
            )
            .await?,
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            if !world.is_true(&choices).await? {
                return Ok(Val::Bool(true));
            }
            let mut each_1 = Each::of(world, &choices).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let choice = thing_2;
                if world
                    .is_instance(
                        &item(world, &world.get(&this, "tokens").await?, &Val::Int(0)).await?,
                        &choice,
                    )
                    .await?
                {
                    return Ok(Val::Bool(true));
                }
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `ruamel.yaml.scanner:RoundTripScanner.peek_token`
fn round_trip_scanner_peek_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        while world
            .is_true(
                &world
                    .call(&this, "need_more_tokens", Args::default())
                    .await?,
            )
            .await?
        {
            world
                .call(&this, "fetch_more_tokens", Args::default())
                .await?;
        }
        world
            .call(&this, "_gather_comments", Args::default())
            .await?;
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "tokens").await?]),
            )
            .await?,
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return item(world, &world.get(&this, "tokens").await?, &Val::Int(0)).await;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:RoundTripScanner._gather_comments`
fn round_trip_scanner_gather_comments(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let comments = list(vec![]);
        if !(world.is_true(&world.get(&this, "tokens").await?).await?) {
            return Ok(comments.clone());
        }
        let mut comment = Val::None;
        if world
            .is_instance(
                &item(world, &world.get(&this, "tokens").await?, &Val::Int(0)).await?,
                &world
                    .get(
                        &world.look_up("ruamel.yaml.scanner:tokens").await?,
                        "CommentToken",
                    )
                    .await?,
            )
            .await?
        {
            comment = world
                .call(
                    &world.get(&this, "tokens").await?,
                    "pop",
                    Args::new([Val::Int(0)]),
                )
                .await?;
            let own_1 = this.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_1, "tokens_taken").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_1, "tokens_taken", new).await?;
            world
                .call(&comments, "append", Args::new([comment.clone()]))
                .await?;
        }
        while world
            .is_true(
                &world
                    .call(&this, "need_more_tokens", Args::default())
                    .await?,
            )
            .await?
        {
            world
                .call(&this, "fetch_more_tokens", Args::default())
                .await?;
            if !(world.is_true(&world.get(&this, "tokens").await?).await?) {
                return Ok(comments.clone());
            }
            if world
                .is_instance(
                    &item(world, &world.get(&this, "tokens").await?, &Val::Int(0)).await?,
                    &world
                        .get(
                            &world.look_up("ruamel.yaml.scanner:tokens").await?,
                            "CommentToken",
                        )
                        .await?,
                )
                .await?
            {
                let own_2 = this.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_2, "tokens_taken").await?,
                    &Val::Int(1),
                )
                .await?;
                world.set(&own_2, "tokens_taken", new).await?;
                comment = world
                    .call(
                        &world.get(&this, "tokens").await?,
                        "pop",
                        Args::new([Val::Int(0)]),
                    )
                    .await?;
                world
                    .call(&comments, "append", Args::new([comment.clone()]))
                    .await?;
            }
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([comments.clone()])).await?,
            &Val::Int(1),
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            world
                .call(
                    &item(world, &world.get(&this, "tokens").await?, &Val::Int(0)).await?,
                    "add_pre_comments",
                    Args::new([comments.clone()]),
                )
                .await?;
        }
        if !(world.is_true(&world.get(&this, "done").await?).await?)
            && (ordered(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&this, "tokens").await?]),
                )
                .await?,
                &Val::Int(2),
                std::cmp::Ordering::is_lt,
            )
            .await?)
        {
            world
                .call(&this, "fetch_more_tokens", Args::default())
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:RoundTripScanner.get_token`
fn round_trip_scanner_get_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        while world
            .is_true(
                &world
                    .call(&this, "need_more_tokens", Args::default())
                    .await?,
            )
            .await?
        {
            world
                .call(&this, "fetch_more_tokens", Args::default())
                .await?;
        }
        world
            .call(&this, "_gather_comments", Args::default())
            .await?;
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "tokens").await?]),
            )
            .await?,
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            if (ordered(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&this, "tokens").await?]),
                )
                .await?,
                &Val::Int(1),
                std::cmp::Ordering::is_gt,
            )
            .await?)
                && world
                    .is_instance(
                        &item(world, &world.get(&this, "tokens").await?, &Val::Int(0)).await?,
                        &Val::tuple([
                            world
                                .get(
                                    &world.look_up("ruamel.yaml.scanner:tokens").await?,
                                    "ScalarToken",
                                )
                                .await?,
                            world
                                .get(
                                    &world.look_up("ruamel.yaml.scanner:tokens").await?,
                                    "ValueToken",
                                )
                                .await?,
                            world
                                .get(
                                    &world.look_up("ruamel.yaml.scanner:tokens").await?,
                                    "FlowSequenceEndToken",
                                )
                                .await?,
                            world
                                .get(
                                    &world.look_up("ruamel.yaml.scanner:tokens").await?,
                                    "FlowMappingEndToken",
                                )
                                .await?,
                        ]),
                    )
                    .await?
                && world
                    .is_instance(
                        &item(world, &world.get(&this, "tokens").await?, &Val::Int(1)).await?,
                        &world
                            .get(
                                &world.look_up("ruamel.yaml.scanner:tokens").await?,
                                "CommentToken",
                            )
                            .await?,
                    )
                    .await?
                && (equal(
                    world,
                    &world
                        .get(
                            &item(world, &world.get(&this, "tokens").await?, &Val::Int(0)).await?,
                            "end_mark.line",
                        )
                        .await?,
                    &world
                        .get(
                            &item(world, &world.get(&this, "tokens").await?, &Val::Int(1)).await?,
                            "start_mark.line",
                        )
                        .await?,
                )
                .await?)
            {
                let own_1 = this.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_1, "tokens_taken").await?,
                    &Val::Int(1),
                )
                .await?;
                world.set(&own_1, "tokens_taken", new).await?;
                let c = world
                    .call(
                        &world.get(&this, "tokens").await?,
                        "pop",
                        Args::new([Val::Int(1)]),
                    )
                    .await?;
                world
                    .call(&this, "fetch_more_tokens", Args::default())
                    .await?;
                while (ordered(
                    world,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([world.get(&this, "tokens").await?]),
                    )
                    .await?,
                    &Val::Int(1),
                    std::cmp::Ordering::is_gt,
                )
                .await?)
                    && world
                        .is_instance(
                            &item(world, &world.get(&this, "tokens").await?, &Val::Int(1)).await?,
                            &world
                                .get(
                                    &world.look_up("ruamel.yaml.scanner:tokens").await?,
                                    "CommentToken",
                                )
                                .await?,
                        )
                        .await?
                {
                    let own_2 = this.clone();
                    let new = change(
                        world,
                        Op::Add,
                        &world.get(&own_2, "tokens_taken").await?,
                        &Val::Int(1),
                    )
                    .await?;
                    world.set(&own_2, "tokens_taken", new).await?;
                    let c1 = world
                        .call(
                            &world.get(&this, "tokens").await?,
                            "pop",
                            Args::new([Val::Int(1)]),
                        )
                        .await?;
                    world
                        .set(
                            &c,
                            "value",
                            op(
                                world,
                                Op::Add,
                                &op(
                                    world,
                                    Op::Add,
                                    &world.get(&c, "value").await?,
                                    &op(
                                        world,
                                        Op::Mul,
                                        &text(" "),
                                        &world.get(&c1, "start_mark.column").await?,
                                    )
                                    .await?,
                                )
                                .await?,
                                &world.get(&c1, "value").await?,
                            )
                            .await?,
                        )
                        .await?;
                    world
                        .call(&this, "fetch_more_tokens", Args::default())
                        .await?;
                }
                world
                    .call(
                        &item(world, &world.get(&this, "tokens").await?, &Val::Int(0)).await?,
                        "add_post_comment",
                        Args::new([c.clone()]),
                    )
                    .await?;
            } else if (ordered(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&this, "tokens").await?]),
                )
                .await?,
                &Val::Int(1),
                std::cmp::Ordering::is_gt,
            )
            .await?)
                && world
                    .is_instance(
                        &item(world, &world.get(&this, "tokens").await?, &Val::Int(0)).await?,
                        &world
                            .get(
                                &world.look_up("ruamel.yaml.scanner:tokens").await?,
                                "ScalarToken",
                            )
                            .await?,
                    )
                    .await?
                && world
                    .is_instance(
                        &item(world, &world.get(&this, "tokens").await?, &Val::Int(1)).await?,
                        &world
                            .get(
                                &world.look_up("ruamel.yaml.scanner:tokens").await?,
                                "CommentToken",
                            )
                            .await?,
                    )
                    .await?
                && (!equal(
                    world,
                    &world
                        .get(
                            &item(world, &world.get(&this, "tokens").await?, &Val::Int(0)).await?,
                            "end_mark.line",
                        )
                        .await?,
                    &world
                        .get(
                            &item(world, &world.get(&this, "tokens").await?, &Val::Int(1)).await?,
                            "start_mark.line",
                        )
                        .await?,
                )
                .await?)
            {
                let own_3 = this.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_3, "tokens_taken").await?,
                    &Val::Int(1),
                )
                .await?;
                world.set(&own_3, "tokens_taken", new).await?;
                let c = world
                    .call(
                        &world.get(&this, "tokens").await?,
                        "pop",
                        Args::new([Val::Int(1)]),
                    )
                    .await?;
                world
                    .set(
                        &c,
                        "value",
                        op(
                            world,
                            Op::Add,
                            &op(
                                world,
                                Op::Add,
                                &op(
                                    world,
                                    Op::Mul,
                                    &text("\n"),
                                    &op(
                                        world,
                                        Op::Sub,
                                        &world.get(&c, "start_mark.line").await?,
                                        &world
                                            .get(
                                                &item(
                                                    world,
                                                    &world.get(&this, "tokens").await?,
                                                    &Val::Int(0),
                                                )
                                                .await?,
                                                "end_mark.line",
                                            )
                                            .await?,
                                    )
                                    .await?,
                                )
                                .await?,
                                &op(
                                    world,
                                    Op::Mul,
                                    &text(" "),
                                    &world.get(&c, "start_mark.column").await?,
                                )
                                .await?,
                            )
                            .await?,
                            &world.get(&c, "value").await?,
                        )
                        .await?,
                    )
                    .await?;
                world
                    .call(
                        &item(world, &world.get(&this, "tokens").await?, &Val::Int(0)).await?,
                        "add_post_comment",
                        Args::new([c.clone()]),
                    )
                    .await?;
                world
                    .call(&this, "fetch_more_tokens", Args::default())
                    .await?;
                while (ordered(
                    world,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([world.get(&this, "tokens").await?]),
                    )
                    .await?,
                    &Val::Int(1),
                    std::cmp::Ordering::is_gt,
                )
                .await?)
                    && world
                        .is_instance(
                            &item(world, &world.get(&this, "tokens").await?, &Val::Int(1)).await?,
                            &world
                                .get(
                                    &world.look_up("ruamel.yaml.scanner:tokens").await?,
                                    "CommentToken",
                                )
                                .await?,
                        )
                        .await?
                {
                    let own_4 = this.clone();
                    let new = change(
                        world,
                        Op::Add,
                        &world.get(&own_4, "tokens_taken").await?,
                        &Val::Int(1),
                    )
                    .await?;
                    world.set(&own_4, "tokens_taken", new).await?;
                    let c1 = world
                        .call(
                            &world.get(&this, "tokens").await?,
                            "pop",
                            Args::new([Val::Int(1)]),
                        )
                        .await?;
                    world
                        .set(
                            &c,
                            "value",
                            op(
                                world,
                                Op::Add,
                                &op(
                                    world,
                                    Op::Add,
                                    &world.get(&c, "value").await?,
                                    &op(
                                        world,
                                        Op::Mul,
                                        &text(" "),
                                        &world.get(&c1, "start_mark.column").await?,
                                    )
                                    .await?,
                                )
                                .await?,
                                &world.get(&c1, "value").await?,
                            )
                            .await?,
                        )
                        .await?;
                    world
                        .call(&this, "fetch_more_tokens", Args::default())
                        .await?;
                }
            }
            let own_5 = this.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_5, "tokens_taken").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_5, "tokens_taken", new).await?;
            return world
                .call(
                    &world.get(&this, "tokens").await?,
                    "pop",
                    Args::new([Val::Int(0)]),
                )
                .await;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:RoundTripScanner.fetch_comment`
fn round_trip_scanner_fetch_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let comment = locals.take("comment");
        let [part_1, part_2, part_3] = unpack(world, &comment).await?;
        let mut value = part_1;
        let start_mark = part_2;
        let end_mark = part_3;
        while world.is_true(&value).await?
            && (equal(
                world,
                &item(world, &value, &Val::Int(-1)).await?,
                &text(" "),
            )
            .await?)
        {
            value = item(
                world,
                &value,
                &slice(world, Val::None, Val::Int(-1), Val::None).await?,
            )
            .await?;
        }
        world
            .call(
                &world.get(&this, "tokens").await?,
                "append",
                Args::new([world
                    .call(
                        &world.look_up("ruamel.yaml.scanner:tokens").await?,
                        "CommentToken",
                        Args::new([value.clone(), start_mark.clone(), end_mark.clone()]),
                    )
                    .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:RoundTripScanner.scan_to_next_token`
fn round_trip_scanner_scan_to_next_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let srp = world.get(&this, "reader.peek").await?;
        let srf = world.get(&this, "reader.forward").await?;
        if (equal(
            world,
            &world.get(&this, "reader.index").await?,
            &Val::Int(0),
        )
        .await?)
            && (equal(
                world,
                &world.call(&srp, "__call__", Args::default()).await?,
                &text("\u{feff}"),
            )
            .await?)
        {
            world.call(&srf, "__call__", Args::default()).await?;
        }
        let mut found = Val::Bool(false);
        let white_space = if ordered(
            world,
            &world.get(&this, "flow_level").await?,
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            text(" \t")
        } else {
            text(" ")
        };
        let mut start_mark = Val::None;
        let mut comment = Val::None;
        let mut end_mark = Val::None;
        while !world.is_true(&found).await? {
            while contains(
                world,
                &white_space,
                &world.call(&srp, "__call__", Args::default()).await?,
            )
            .await?
            {
                world.call(&srf, "__call__", Args::default()).await?;
            }
            let mut ch = world.call(&srp, "__call__", Args::default()).await?;
            if equal(world, &ch, &text("#")).await? {
                start_mark = world
                    .call(
                        &world.get(&this, "reader").await?,
                        "get_mark",
                        Args::default(),
                    )
                    .await?;
                comment = ch.clone();
                world.call(&srf, "__call__", Args::default()).await?;
                while !contains(
                    world,
                    &world.look_up("ruamel.yaml.scanner:_THE_END").await?,
                    &ch,
                )
                .await?
                {
                    ch = world.call(&srp, "__call__", Args::default()).await?;
                    if equal(world, &ch, &text("\u{0}")).await? {
                        comment = change(world, Op::Add, &comment, &text("\n")).await?;
                        break;
                    }
                    comment = change(world, Op::Add, &comment, &ch).await?;
                    world.call(&srf, "__call__", Args::default()).await?;
                }
                ch = world
                    .call(&this, "scan_line_break", Args::default())
                    .await?;
                while ordered(
                    world,
                    &call(world, "builtins:len", Args::new([ch.clone()])).await?,
                    &Val::Int(0),
                    std::cmp::Ordering::is_gt,
                )
                .await?
                {
                    comment = change(world, Op::Add, &comment, &ch).await?;
                    ch = world
                        .call(&this, "scan_line_break", Args::default())
                        .await?;
                }
                end_mark = world
                    .call(
                        &world.get(&this, "reader").await?,
                        "get_mark",
                        Args::default(),
                    )
                    .await?;
                if !(world
                    .is_true(&world.get(&this, "flow_level").await?)
                    .await?)
                {
                    world
                        .set(&this, "allow_simple_key", Val::Bool(true))
                        .await?;
                }
                return Ok(Val::tuple([
                    comment.clone(),
                    start_mark.clone(),
                    end_mark.clone(),
                ]));
            }
            if !equal(
                world,
                &world
                    .call(&this, "scan_line_break", Args::default())
                    .await?,
                &text(""),
            )
            .await?
            {
                start_mark = world
                    .call(
                        &world.get(&this, "reader").await?,
                        "get_mark",
                        Args::default(),
                    )
                    .await?;
                if !(world
                    .is_true(&world.get(&this, "flow_level").await?)
                    .await?)
                {
                    world
                        .set(&this, "allow_simple_key", Val::Bool(true))
                        .await?;
                }
                ch = world.call(&srp, "__call__", Args::default()).await?;
                if equal(world, &ch, &text("\n")).await? {
                    start_mark = world
                        .call(
                            &world.get(&this, "reader").await?,
                            "get_mark",
                            Args::default(),
                        )
                        .await?;
                    comment = text("");
                    while world.is_true(&ch).await? {
                        ch = world
                            .call(
                                &this,
                                "scan_line_break",
                                Args::default().with("empty_line", Val::Bool(true)),
                            )
                            .await?;
                        comment = change(world, Op::Add, &comment, &ch).await?;
                    }
                    if equal(
                        world,
                        &world.call(&srp, "__call__", Args::default()).await?,
                        &text("#"),
                    )
                    .await?
                    {
                        comment = op(
                            world,
                            Op::Add,
                            &item(
                                world,
                                &world
                                    .call(&comment, "rsplit", Args::new([text("\n"), Val::Int(1)]))
                                    .await?,
                                &Val::Int(0),
                            )
                            .await?,
                            &text("\n"),
                        )
                        .await?;
                    }
                    end_mark = world
                        .call(
                            &world.get(&this, "reader").await?,
                            "get_mark",
                            Args::default(),
                        )
                        .await?;
                    return Ok(Val::tuple([
                        comment.clone(),
                        start_mark.clone(),
                        end_mark.clone(),
                    ]));
                }
            } else {
                found = Val::Bool(true);
            }
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:RoundTripScanner.scan_line_break`
fn round_trip_scanner_scan_line_break(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let empty_line = locals.take("empty_line");
        let ch = world
            .call(&world.get(&this, "reader").await?, "peek", Args::default())
            .await?;
        if contains(world, &text("\r\n\u{85}"), &ch).await? {
            if equal(
                world,
                &world
                    .call(
                        &world.get(&this, "reader").await?,
                        "prefix",
                        Args::new([Val::Int(2)]),
                    )
                    .await?,
                &text("\r\n"),
            )
            .await?
            {
                world
                    .call(
                        &world.get(&this, "reader").await?,
                        "forward",
                        Args::new([Val::Int(2)]),
                    )
                    .await?;
            } else {
                world
                    .call(
                        &world.get(&this, "reader").await?,
                        "forward",
                        Args::default(),
                    )
                    .await?;
            }
            return Ok(text("\n"));
        } else if contains(world, &text("\u{2028}\u{2029}"), &ch).await? {
            world
                .call(
                    &world.get(&this, "reader").await?,
                    "forward",
                    Args::default(),
                )
                .await?;
            return Ok(ch.clone());
        } else if world.is_true(&empty_line).await? && (contains(world, &text("\t "), &ch).await?) {
            world
                .call(
                    &world.get(&this, "reader").await?,
                    "forward",
                    Args::default(),
                )
                .await?;
            return Ok(ch.clone());
        }
        Ok(text(""))
    })
}

/// `ruamel.yaml.scanner:RoundTripScanner.scan_block_scalar`
fn round_trip_scanner_scan_block_scalar(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let style = locals.take("style");
        let rt = locals.take("rt");
        world
            .call(
                &world.look_up("ruamel.yaml.scanner:Scanner").await?,
                "scan_block_scalar",
                Args::new([this.clone(), style.clone()]).with("rt", rt.clone()),
            )
            .await
    })
}

/// `ruamel.yaml.scanner:RoundTripScanner.scan_uri_escapes`
fn round_trip_scanner_scan_uri_escapes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let start_mark = locals.take("start_mark");
        let srp = world.get(&this, "reader.peek").await?;
        let srf = world.get(&this, "reader.forward").await?;
        let code_bytes = list(vec![]);
        let mut chunk = text("");
        let mark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        let mut k = Val::None;
        while equal(
            world,
            &world.call(&srp, "__call__", Args::default()).await?,
            &text("%"),
        )
        .await?
        {
            chunk = change(world, Op::Add, &chunk, &text("%")).await?;
            world.call(&srf, "__call__", Args::default()).await?;
            let mut each_1 = Each::of(
                world,
                &call(world, "builtins:range", Args::new([Val::Int(2)])).await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                k = thing_2;
                if !contains(
                    world,
                    &text("0123456789ABCDEFabcdef"),
                    &world.call(&srp, "__call__", Args::new([k.clone()])).await?,
                )
                .await?
                {
                    return Err(raised(world, &call(world, "ruamel.yaml.scanner:ScannerError", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("while scanning an ");
shown_3 += &shown(world, &name, 's', "").await?;
Val::from(shown_3) }, start_mark.clone(), { let mut shown_4 = String::new();
shown_4.push_str("expected URI escape sequence of 2 hexdecimal numbers, but found ");
shown_4 += &shown(world, &world.call(&srp, "__call__", Args::new([k.clone()])).await?, 'r', "").await?;
Val::from(shown_4) }, world.call(&world.get(&this, "reader").await?, "get_mark", Args::default()).await?])).await?).await);
                }
            }
            world
                .call(
                    &code_bytes,
                    "append",
                    Args::new([call(
                        world,
                        "builtins:int",
                        Args::new([
                            world
                                .call(
                                    &world.get(&this, "reader").await?,
                                    "prefix",
                                    Args::new([Val::Int(2)]),
                                )
                                .await?,
                            Val::Int(16),
                        ]),
                    )
                    .await?]),
                )
                .await?;
            chunk = change(
                world,
                Op::Add,
                &chunk,
                &world
                    .call(
                        &world.get(&this, "reader").await?,
                        "prefix",
                        Args::new([Val::Int(2)]),
                    )
                    .await?,
            )
            .await?;
            world
                .call(&srf, "__call__", Args::new([Val::Int(2)]))
                .await?;
        }
        let mut done_5 = block(async {
            let _unused = world
                .call(
                    &call(world, "builtins:bytes", Args::new([code_bytes.clone()])).await?,
                    "decode",
                    Args::new([text("utf-8")]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:UnicodeDecodeError")?).await? {
                let exc = Val::from(error_6.clone());
                done_5 = block(async {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "ruamel.yaml.scanner:ScannerError",
                            Args::new([
                                {
                                    let mut shown_7 = String::new();
                                    shown_7.push_str("while scanning an ");
                                    shown_7 += &shown(world, &name, 's', "").await?;
                                    Val::from(shown_7)
                                },
                                start_mark.clone(),
                                call(world, "builtins:str", Args::new([exc.clone()])).await?,
                                mark.clone(),
                            ]),
                        )
                        .await?,
                    )
                    .await);
                })
                .await;
            }
        }
        done_5?;
        Ok(chunk.clone())
    })
}

/// `ruamel.yaml.scanner:CommentBase.__init__`
fn comment_base_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let value = locals.take("value");
        let line = locals.take("line");
        let column = locals.take("column");
        world.set(&this, "value", value.clone()).await?;
        world.set(&this, "line", line.clone()).await?;
        world.set(&this, "column", column.clone()).await?;
        world.set(&this, "used", text(" ")).await?;
        if !equal(
            world,
            &world.look_up("ruamel.yaml.scanner:_debug").await?,
            &Val::Int(0),
        )
        .await?
        {
            let inspect = world.look_up("inspect").await?;
            let info = world
                .call(
                    &inspect,
                    "getframeinfo",
                    Args::new([item(
                        world,
                        &item(
                            world,
                            &world.call(&inspect, "stack", Args::default()).await?,
                            &Val::Int(3),
                        )
                        .await?,
                        &Val::Int(0),
                    )
                    .await?]),
                )
                .await?;
            world
                .set(&this, "function", world.get(&info, "function").await?)
                .await?;
            world
                .set(&this, "fline", world.get(&info, "lineno").await?)
                .await?;
            world.set(&this, "ufun", Val::None).await?;
            world.set(&this, "uline", Val::None).await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:CommentBase.set_used`
fn comment_base_set_used(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let v = locals.take("v");
        world.set(&this, "used", v.clone()).await?;
        if !equal(
            world,
            &world.look_up("ruamel.yaml.scanner:_debug").await?,
            &Val::Int(0),
        )
        .await?
        {
            let inspect = world.look_up("inspect").await?;
            let info = world
                .call(
                    &inspect,
                    "getframeinfo",
                    Args::new([item(
                        world,
                        &item(
                            world,
                            &world.call(&inspect, "stack", Args::default()).await?,
                            &Val::Int(1),
                        )
                        .await?,
                        &Val::Int(0),
                    )
                    .await?]),
                )
                .await?;
            world
                .set(&this, "ufun", world.get(&info, "function").await?)
                .await?;
            world
                .set(&this, "uline", world.get(&info, "lineno").await?)
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:CommentBase.set_assigned`
fn comment_base_set_assigned(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.set(&this, "used", text("|")).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:CommentBase.__str__`
fn comment_base_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &world.get(&this, "value").await?, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `ruamel.yaml.scanner:CommentBase.__repr__`
fn comment_base_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &world.get(&this, "value").await?, 'r', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `ruamel.yaml.scanner:CommentBase.info`
fn comment_base_info(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let xv = op(
            world,
            Op::Add,
            &world.get(&this, "value").await?,
            &text("\""),
        )
        .await?;
        let name = world.get(&this, "name").await?;
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &name, ' ', "").await?;
            shown_1 += &shown(world, &world.get(&this, "used").await?, ' ', "").await?;
            shown_1.push_str(" ");
            shown_1 += &shown(world, &world.get(&this, "line").await?, ' ', "2").await?;
            shown_1.push_str(":");
            shown_1 += &shown(world, &world.get(&this, "column").await?, ' ', "<2").await?;
            shown_1.push_str(" \"");
            shown_1 += &shown(world, &xv, ' ', "40s").await?;
            shown_1.push_str(" ");
            shown_1 += &shown(world, &world.get(&this, "function").await?, ' ', "").await?;
            shown_1.push_str(":");
            shown_1 += &shown(world, &world.get(&this, "fline").await?, ' ', "").await?;
            shown_1.push_str(" ");
            shown_1 += &shown(world, &world.get(&this, "ufun").await?, ' ', "").await?;
            shown_1.push_str(":");
            shown_1 += &shown(world, &world.get(&this, "uline").await?, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `ruamel.yaml.scanner:EOLComment.__init__`
fn eolcomment_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let value = locals.take("value");
        let line = locals.take("line");
        let column = locals.take("column");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("ruamel.yaml.scanner:EOLComment"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([value.clone(), line.clone(), column.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:FullLineComment.__init__`
fn full_line_comment_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let value = locals.take("value");
        let line = locals.take("line");
        let column = locals.take("column");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("ruamel.yaml.scanner:FullLineComment"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([value.clone(), line.clone(), column.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:BlankLineComment.__init__`
fn blank_line_comment_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let value = locals.take("value");
        let line = locals.take("line");
        let column = locals.take("column");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("ruamel.yaml.scanner:BlankLineComment"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([value.clone(), line.clone(), column.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:ScannedComments.__init__`
fn scanned_comments_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .set(&this, "comments", NewDict::default().done())
            .await?;
        world.set(&this, "unused", list(vec![])).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:ScannedComments.add_eol_comment`
fn scanned_comments_add_eol_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let comment = locals.take("comment");
        let column = locals.take("column");
        let line = locals.take("line");
        if equal(
            world,
            &world
                .call(&comment, "count", Args::new([text("\n")]))
                .await?,
            &Val::Int(1),
        )
        .await?
        {
            if !(equal(
                world,
                &item(world, &comment, &Val::Int(-1)).await?,
                &text("\n"),
            )
            .await?)
            {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
        } else {
            if !(!contains(world, &comment, &text("\n")).await?) {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
        }
        let value_1 = call(
            world,
            "ruamel.yaml.scanner:EOLComment",
            Args::new([
                item(
                    world,
                    &comment,
                    &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                )
                .await?,
                line.clone(),
                column.clone(),
            ]),
        )
        .await?;
        let new_2 = value_1.clone();
        put_item(world, &world.get(&this, "comments").await?, &line, new_2).await?;
        let retval = value_1.clone();
        world
            .call(
                &world.get(&this, "unused").await?,
                "append",
                Args::new([line.clone()]),
            )
            .await?;
        Ok(retval.clone())
    })
}

/// `ruamel.yaml.scanner:ScannedComments.add_blank_line`
fn scanned_comments_add_blank_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let comment = locals.take("comment");
        let column = locals.take("column");
        let line = locals.take("line");
        if !((equal(
            world,
            &world
                .call(&comment, "count", Args::new([text("\n")]))
                .await?,
            &Val::Int(1),
        )
        .await?)
            && (equal(
                world,
                &item(world, &comment, &Val::Int(-1)).await?,
                &text("\n"),
            )
            .await?))
        {
            return Err(raised(
                world,
                &call(world, "builtins:AssertionError", Args::default()).await?,
            )
            .await);
        }
        if !(!contains(world, &world.get(&this, "comments").await?, &line).await?) {
            return Err(raised(
                world,
                &call(world, "builtins:AssertionError", Args::default()).await?,
            )
            .await);
        }
        let value_1 = call(
            world,
            "ruamel.yaml.scanner:BlankLineComment",
            Args::new([
                item(
                    world,
                    &comment,
                    &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                )
                .await?,
                line.clone(),
                column.clone(),
            ]),
        )
        .await?;
        let new_2 = value_1.clone();
        put_item(world, &world.get(&this, "comments").await?, &line, new_2).await?;
        let retval = value_1.clone();
        world
            .call(
                &world.get(&this, "unused").await?,
                "append",
                Args::new([line.clone()]),
            )
            .await?;
        Ok(retval.clone())
    })
}

/// `ruamel.yaml.scanner:ScannedComments.add_full_line_comment`
fn scanned_comments_add_full_line_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let comment = locals.take("comment");
        let column = locals.take("column");
        let line = locals.take("line");
        if !((equal(
            world,
            &world
                .call(&comment, "count", Args::new([text("\n")]))
                .await?,
            &Val::Int(1),
        )
        .await?)
            && (equal(
                world,
                &item(world, &comment, &Val::Int(-1)).await?,
                &text("\n"),
            )
            .await?))
        {
            return Err(raised(
                world,
                &call(world, "builtins:AssertionError", Args::default()).await?,
            )
            .await);
        }
        let value_1 = call(
            world,
            "ruamel.yaml.scanner:FullLineComment",
            Args::new([
                item(
                    world,
                    &comment,
                    &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                )
                .await?,
                line.clone(),
                column.clone(),
            ]),
        )
        .await?;
        let new_2 = value_1.clone();
        put_item(world, &world.get(&this, "comments").await?, &line, new_2).await?;
        let retval = value_1.clone();
        world
            .call(
                &world.get(&this, "unused").await?,
                "append",
                Args::new([line.clone()]),
            )
            .await?;
        Ok(retval.clone())
    })
}

/// `ruamel.yaml.scanner:ScannedComments.__getitem__`
fn scanned_comments_getitem(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let idx = locals.take("idx");
        item(world, &world.get(&this, "comments").await?, &idx).await
    })
}

/// `ruamel.yaml.scanner:ScannedComments.__str__`
fn scanned_comments_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &text("ParsedComments:\n  "),
                &world
                    .call(
                        &text("\n  "),
                        "join",
                        Args::new([list({
                            let mut all_1 = Vec::new();
                            let mut each_2 = Each::of(
                                world,
                                &world
                                    .call(
                                        &world.get(&this, "comments").await?,
                                        "items",
                                        Args::default(),
                                    )
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_3) = each_2.next(world).await? {
                                let [part_4, part_5] = unpack(world, &thing_3).await?;
                                let lineno = part_4;
                                let x = part_5;
                                all_1.push({
                                    let mut shown_6 = String::new();
                                    shown_6 += &shown(world, &lineno, ' ', "2").await?;
                                    shown_6.push_str(" ");
                                    shown_6 += &shown(
                                        world,
                                        &world.call(&x, "info", Args::default()).await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    Val::from(shown_6)
                                });
                            }
                            all_1
                        })]),
                    )
                    .await?,
            )
            .await?,
            &text("\n"),
        )
        .await
    })
}

/// `ruamel.yaml.scanner:ScannedComments.last`
fn scanned_comments_last(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let [part_1, part_2] = unpack(
            world,
            &item(
                world,
                &call(
                    world,
                    "builtins:list",
                    Args::new([world
                        .call(
                            &world.get(&this, "comments").await?,
                            "items",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
                &Val::Int(-1),
            )
            .await?,
        )
        .await?;
        let lineno = part_1;
        let x = part_2;
        Ok({
            let mut shown_3 = String::new();
            shown_3 += &shown(world, &lineno, ' ', "2").await?;
            shown_3.push_str(" ");
            shown_3 += &shown(
                world,
                &world.call(&x, "info", Args::default()).await?,
                ' ',
                "",
            )
            .await?;
            shown_3.push_str("\n");
            Val::from(shown_3)
        })
    })
}

/// `ruamel.yaml.scanner:ScannedComments.any_unprocessed`
fn scanned_comments_any_unprocessed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(Val::Bool(
            ordered(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&this, "unused").await?]),
                )
                .await?,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?,
        ))
    })
}

/// `ruamel.yaml.scanner:ScannedComments.unprocessed`
fn scanned_comments_unprocessed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let use_ = locals.take("use");
        let mut inspect = Val::None;
        let mut first = Val::None;
        let mut info = Val::None;
        while ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "unused").await?]),
            )
            .await?,
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            if !equal(
                world,
                &world.look_up("ruamel.yaml.scanner:_debug").await?,
                &Val::Int(0),
            )
            .await?
            {
                inspect = world.look_up("inspect").await?;
                first = if world.is_true(&use_).await? {
                    world
                        .call(
                            &world.get(&this, "unused").await?,
                            "pop",
                            Args::new([Val::Int(0)]),
                        )
                        .await?
                } else {
                    item(world, &world.get(&this, "unused").await?, &Val::Int(0)).await?
                };
                info = world
                    .call(
                        &inspect,
                        "getframeinfo",
                        Args::new([item(
                            world,
                            &item(
                                world,
                                &world.call(&inspect, "stack", Args::default()).await?,
                                &Val::Int(1),
                            )
                            .await?,
                            &Val::Int(0),
                        )
                        .await?]),
                    )
                    .await?;
                call(
                    world,
                    "ruamel.yaml.scanner:xprintf",
                    Args::new([
                        text("using"),
                        first.clone(),
                        world
                            .get(
                                &item(world, &world.get(&this, "comments").await?, &first).await?,
                                "value",
                            )
                            .await?,
                        world.get(&info, "function").await?,
                        world.get(&info, "lineno").await?,
                    ]),
                )
                .await?;
            }
            locals
                .give(Val::tuple([
                    first.clone(),
                    item(world, &world.get(&this, "comments").await?, &first).await?,
                ]))
                .await?;
            if world.is_true(&use_).await? {
                world
                    .call(
                        &item(world, &world.get(&this, "comments").await?, &first).await?,
                        "set_used",
                        Args::default(),
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:ScannedComments.assign_pre`
fn scanned_comments_assign_pre(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let token = locals.take("token");
        let token_line = world.get(&token, "start_mark.line").await?;
        if !equal(
            world,
            &world.look_up("ruamel.yaml.scanner:_debug").await?,
            &Val::Int(0),
        )
        .await?
        {
            let inspect = world.look_up("inspect").await?;
            let info = world
                .call(
                    &inspect,
                    "getframeinfo",
                    Args::new([item(
                        world,
                        &item(
                            world,
                            &world.call(&inspect, "stack", Args::default()).await?,
                            &Val::Int(1),
                        )
                        .await?,
                        &Val::Int(0),
                    )
                    .await?]),
                )
                .await?;
            call(
                world,
                "ruamel.yaml.scanner:xprintf",
                Args::new([
                    text("assign_pre"),
                    token_line.clone(),
                    world.get(&this, "unused").await?,
                    world.get(&info, "function").await?,
                    world.get(&info, "lineno").await?,
                ]),
            )
            .await?;
        }
        let mut gobbled = Val::Bool(false);
        while world.is_true(&world.get(&this, "unused").await?).await?
            && (ordered(
                world,
                &item(world, &world.get(&this, "unused").await?, &Val::Int(0)).await?,
                &token_line,
                std::cmp::Ordering::is_lt,
            )
            .await?)
        {
            gobbled = Val::Bool(true);
            let first = world
                .call(
                    &world.get(&this, "unused").await?,
                    "pop",
                    Args::new([Val::Int(0)]),
                )
                .await?;
            if !equal(
                world,
                &world.look_up("ruamel.yaml.scanner:_debug").await?,
                &Val::Int(0),
            )
            .await?
            {
                call(
                    world,
                    "ruamel.yaml.scanner:xprintf",
                    Args::new([text("assign_pre < "), first.clone()]),
                )
                .await?;
            }
            world
                .call(
                    &item(world, &world.get(&this, "comments").await?, &first).await?,
                    "set_used",
                    Args::default(),
                )
                .await?;
            world
                .call(&token, "add_comment_pre", Args::new([first.clone()]))
                .await?;
        }
        Ok(gobbled.clone())
    })
}

/// `ruamel.yaml.scanner:ScannedComments.assign_eol`
fn scanned_comments_assign_eol(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let tokens = locals.take("tokens");
        let mut comment_line = Val::None;
        let mut done_1 = block(async {
            comment_line = item(world, &world.get(&this, "unused").await?, &Val::Int(0)).await?;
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
        if !(world
            .is_instance(
                &item(world, &world.get(&this, "comments").await?, &comment_line).await?,
                &world.look_up("ruamel.yaml.scanner:EOLComment").await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let mut idx = Val::Int(1);
        while (ordered(
            world,
            &world
                .get(
                    &item(world, &tokens, &negative(world, &idx).await?).await?,
                    "start_mark.line",
                )
                .await?,
            &comment_line,
            std::cmp::Ordering::is_gt,
        )
        .await?)
            || world
                .is_instance(
                    &item(world, &tokens, &negative(world, &idx).await?).await?,
                    &world.get(&tokens, "ValueToken").await?,
                )
                .await?
        {
            idx = change(world, Op::Add, &idx, &Val::Int(1)).await?;
        }
        if !equal(
            world,
            &world.look_up("ruamel.yaml.scanner:_debug").await?,
            &Val::Int(0),
        )
        .await?
        {
            call(
                world,
                "ruamel.yaml.scanner:xprintf",
                Args::new([text("idx1"), idx.clone()]),
            )
            .await?;
        }
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([tokens.clone()])).await?,
            &idx,
            std::cmp::Ordering::is_gt,
        )
        .await?)
            && world
                .is_instance(
                    &item(world, &tokens, &negative(world, &idx).await?).await?,
                    &world.get(&tokens, "ScalarToken").await?,
                )
                .await?
            && world
                .is_instance(
                    &item(
                        world,
                        &tokens,
                        &negative(world, &op(world, Op::Add, &idx, &Val::Int(1)).await?).await?,
                    )
                    .await?,
                    &world.get(&tokens, "ScalarToken").await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let mut eol_idx = Val::None;
        let mut done_3 = block(async {
            if world
                .is_instance(
                    &item(world, &tokens, &negative(world, &idx).await?).await?,
                    &world.get(&tokens, "ScalarToken").await?,
                )
                .await?
                && world
                    .is_instance(
                        &item(
                            world,
                            &tokens,
                            &negative(world, &op(world, Op::Add, &idx, &Val::Int(1)).await?)
                                .await?,
                        )
                        .await?,
                        &world.get(&tokens, "KeyToken").await?,
                    )
                    .await?
            {
                let mut done_4 = block(async {
                    eol_idx = world
                        .call(
                            &world.get(&this, "unused").await?,
                            "pop",
                            Args::new([Val::Int(0)]),
                        )
                        .await?;
                    world
                        .call(
                            &item(world, &world.get(&this, "comments").await?, &eol_idx).await?,
                            "set_used",
                            Args::default(),
                        )
                        .await?;
                    if !equal(
                        world,
                        &world.look_up("ruamel.yaml.scanner:_debug").await?,
                        &Val::Int(0),
                    )
                    .await?
                    {
                        call(
                            world,
                            "ruamel.yaml.scanner:xprintf",
                            Args::new([
                                text(">>>>>a"),
                                idx.clone(),
                                eol_idx.clone(),
                                world.look_up("ruamel.yaml.scanner:KEYCMNT").await?,
                            ]),
                        )
                        .await?;
                    }
                    world
                        .call(
                            &item(world, &tokens, &negative(world, &idx).await?).await?,
                            "add_comment_eol",
                            Args::new([
                                eol_idx.clone(),
                                world.look_up("ruamel.yaml.scanner:KEYCMNT").await?,
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_5) = &done_4 {
                    let error_5 = error_5.clone();
                    if takes(world, &error_5, &world.name("builtins:IndexError")?).await? {
                        done_4 = block(async {
                            return Err(raised(
                                world,
                                &world.name("builtins:NotImplementedError")?,
                            )
                            .await);
                        })
                        .await;
                    }
                }
                done_4?;
                return Ok(Flow::Return(Val::None));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_3 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:IndexError")?).await? {
                done_3 = block(async {
                    if !equal(
                        world,
                        &world.look_up("ruamel.yaml.scanner:_debug").await?,
                        &Val::Int(0),
                    )
                    .await?
                    {
                        call(
                            world,
                            "ruamel.yaml.scanner:xprintf",
                            Args::new([text("IndexError1")]),
                        )
                        .await?;
                    }
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_3? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let mut done_7 = block(async {
            if world
                .is_instance(
                    &item(world, &tokens, &negative(world, &idx).await?).await?,
                    &world.get(&tokens, "ScalarToken").await?,
                )
                .await?
                && world
                    .is_instance(
                        &item(
                            world,
                            &tokens,
                            &negative(world, &op(world, Op::Add, &idx, &Val::Int(1)).await?)
                                .await?,
                        )
                        .await?,
                        &Val::tuple([
                            world.get(&tokens, "ValueToken").await?,
                            world.get(&tokens, "BlockEntryToken").await?,
                        ]),
                    )
                    .await?
            {
                let mut done_8 = block(async {
                    eol_idx = world
                        .call(
                            &world.get(&this, "unused").await?,
                            "pop",
                            Args::new([Val::Int(0)]),
                        )
                        .await?;
                    world
                        .call(
                            &item(world, &world.get(&this, "comments").await?, &eol_idx).await?,
                            "set_used",
                            Args::default(),
                        )
                        .await?;
                    world
                        .call(
                            &item(world, &tokens, &negative(world, &idx).await?).await?,
                            "add_comment_eol",
                            Args::new([
                                eol_idx.clone(),
                                world.look_up("ruamel.yaml.scanner:VALUECMNT").await?,
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_9) = &done_8 {
                    let error_9 = error_9.clone();
                    if takes(world, &error_9, &world.name("builtins:IndexError")?).await? {
                        done_8 = block(async {
                            return Err(raised(
                                world,
                                &world.name("builtins:NotImplementedError")?,
                            )
                            .await);
                        })
                        .await;
                    }
                }
                done_8?;
                return Ok(Flow::Return(Val::None));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_10) = &done_7 {
            let error_10 = error_10.clone();
            if takes(world, &error_10, &world.name("builtins:IndexError")?).await? {
                done_7 = block(async {
                    if !equal(
                        world,
                        &world.look_up("ruamel.yaml.scanner:_debug").await?,
                        &Val::Int(0),
                    )
                    .await?
                    {
                        call(
                            world,
                            "ruamel.yaml.scanner:xprintf",
                            Args::new([text("IndexError2")]),
                        )
                        .await?;
                    }
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_7? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let mut each_11 = Each::of(world, &tokens).await?;
        while let Some(thing_12) = each_11.next(world).await? {
            let t = thing_12;
            call(
                world,
                "ruamel.yaml.scanner:xprintf",
                Args::new([text("tt-"), t.clone()]),
            )
            .await?;
        }
        if !equal(
            world,
            &world.look_up("ruamel.yaml.scanner:_debug").await?,
            &Val::Int(0),
        )
        .await?
        {
            call(
                world,
                "ruamel.yaml.scanner:xprintf",
                Args::new([
                    text("not implemented EOL"),
                    call(
                        world,
                        "builtins:type",
                        Args::new([item(world, &tokens, &negative(world, &idx).await?).await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
        }
        let sys = world.look_up("sys").await?;
        world.call(&sys, "exit", Args::new([Val::Int(0)])).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:ScannedComments.assign_post`
fn scanned_comments_assign_post(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let token = locals.take("token");
        let token_line = world.get(&token, "start_mark.line").await?;
        if !equal(
            world,
            &world.look_up("ruamel.yaml.scanner:_debug").await?,
            &Val::Int(0),
        )
        .await?
        {
            let inspect = world.look_up("inspect").await?;
            let info = world
                .call(
                    &inspect,
                    "getframeinfo",
                    Args::new([item(
                        world,
                        &item(
                            world,
                            &world.call(&inspect, "stack", Args::default()).await?,
                            &Val::Int(1),
                        )
                        .await?,
                        &Val::Int(0),
                    )
                    .await?]),
                )
                .await?;
            call(
                world,
                "ruamel.yaml.scanner:xprintf",
                Args::new([
                    text("assign_post"),
                    token_line.clone(),
                    world.get(&this, "unused").await?,
                    world.get(&info, "function").await?,
                    world.get(&info, "lineno").await?,
                ]),
            )
            .await?;
        }
        let mut gobbled = Val::Bool(false);
        while world.is_true(&world.get(&this, "unused").await?).await?
            && (ordered(
                world,
                &item(world, &world.get(&this, "unused").await?, &Val::Int(0)).await?,
                &token_line,
                std::cmp::Ordering::is_lt,
            )
            .await?)
        {
            gobbled = Val::Bool(true);
            let first = world
                .call(
                    &world.get(&this, "unused").await?,
                    "pop",
                    Args::new([Val::Int(0)]),
                )
                .await?;
            if !equal(
                world,
                &world.look_up("ruamel.yaml.scanner:_debug").await?,
                &Val::Int(0),
            )
            .await?
            {
                call(
                    world,
                    "ruamel.yaml.scanner:xprintf",
                    Args::new([text("assign_post < "), first.clone()]),
                )
                .await?;
            }
            world
                .call(
                    &item(world, &world.get(&this, "comments").await?, &first).await?,
                    "set_used",
                    Args::default(),
                )
                .await?;
            world
                .call(&token, "add_comment_post", Args::new([first.clone()]))
                .await?;
        }
        Ok(gobbled.clone())
    })
}

/// `ruamel.yaml.scanner:ScannedComments.str_unprocessed`
fn scanned_comments_str_unprocessed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &text(""),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &world
                            .call(
                                &world.get(&this, "comments").await?,
                                "items",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let [part_4, part_5] = unpack(world, &thing_3).await?;
                        let ind = part_4;
                        let x = part_5;
                        if !(equal(world, &world.get(&x, "used").await?, &text(" ")).await?) {
                            continue;
                        }
                        all_1.push({
                            let mut shown_6 = String::new();
                            shown_6.push_str("  ");
                            shown_6 += &shown(world, &ind, ' ', "2").await?;
                            shown_6.push_str(" ");
                            shown_6 += &shown(
                                world,
                                &world.call(&x, "info", Args::default()).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_6.push_str("\n");
                            Val::from(shown_6)
                        });
                    }
                    all_1
                })]),
            )
            .await
    })
}

/// `ruamel.yaml.scanner:RoundTripScannerSC.__init__`
fn round_trip_scanner_sc_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let arg = locals.take("arg");
        let kw = locals.take("kw");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("ruamel.yaml.scanner:RoundTripScannerSC"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::default()
                    .all(&arg, world)
                    .await?
                    .all_named(&kw, world)
                    .await?,
            )
            .await?;
        if !(!world.get(&this, "loader").await?.is_none()) {
            return Err(raised(
                world,
                &call(world, "builtins:AssertionError", Args::default()).await?,
            )
            .await);
        }
        world.set(&this, "comments", Val::None).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:RoundTripScannerSC.get_token`
fn round_trip_scanner_sc_get_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        while world
            .is_true(
                &world
                    .call(&this, "need_more_tokens", Args::default())
                    .await?,
            )
            .await?
        {
            world
                .call(&this, "fetch_more_tokens", Args::default())
                .await?;
        }
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "tokens").await?]),
            )
            .await?,
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            if world
                .is_instance(
                    &item(world, &world.get(&this, "tokens").await?, &Val::Int(0)).await?,
                    &world
                        .get(
                            &world.look_up("ruamel.yaml.scanner:tokens").await?,
                            "BlockEndToken",
                        )
                        .await?,
                )
                .await?
            {
                world
                    .call(
                        &world.get(&this, "comments").await?,
                        "assign_post",
                        Args::new([
                            item(world, &world.get(&this, "tokens").await?, &Val::Int(0)).await?,
                        ]),
                    )
                    .await?;
            } else {
                world
                    .call(
                        &world.get(&this, "comments").await?,
                        "assign_pre",
                        Args::new([
                            item(world, &world.get(&this, "tokens").await?, &Val::Int(0)).await?,
                        ]),
                    )
                    .await?;
            }
            let own_1 = this.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_1, "tokens_taken").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_1, "tokens_taken", new).await?;
            return world
                .call(
                    &world.get(&this, "tokens").await?,
                    "pop",
                    Args::new([Val::Int(0)]),
                )
                .await;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:RoundTripScannerSC.need_more_tokens`
fn round_trip_scanner_sc_need_more_tokens(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.get(&this, "comments").await?.is_none() {
            let value_1 = call(
                world,
                "ruamel.yaml.scanner:ScannedComments",
                Args::default(),
            )
            .await?;
            let new_2 = value_1.clone();
            world
                .set(&world.get(&this, "loader").await?, "parsed_comments", new_2)
                .await?;
            world.set(&this, "comments", value_1.clone()).await?;
        }
        if world.is_true(&world.get(&this, "done").await?).await? {
            return Ok(Val::Bool(false));
        }
        if equal(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "tokens").await?]),
            )
            .await?,
            &Val::Int(0),
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        world
            .call(&this, "stale_possible_simple_keys", Args::default())
            .await?;
        if equal(
            world,
            &world
                .call(&this, "next_possible_simple_key", Args::default())
                .await?,
            &world.get(&this, "tokens_taken").await?,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "tokens").await?]),
            )
            .await?,
            &Val::Int(2),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        if equal(
            world,
            &world
                .get(
                    &item(world, &world.get(&this, "tokens").await?, &Val::Int(0)).await?,
                    "start_mark.line",
                )
                .await?,
            &world
                .get(
                    &item(world, &world.get(&this, "tokens").await?, &Val::Int(-1)).await?,
                    "start_mark.line",
                )
                .await?,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        if true {
            if !equal(
                world,
                &world.look_up("ruamel.yaml.scanner:_debug").await?,
                &Val::Int(0),
            )
            .await?
            {
                call(
                    world,
                    "ruamel.yaml.scanner:xprintf",
                    Args::new([
                        text("-x--"),
                        call(
                            world,
                            "builtins:len",
                            Args::new([world.get(&this, "tokens").await?]),
                        )
                        .await?,
                    ]),
                )
                .await?;
                let mut each_3 = Each::of(world, &world.get(&this, "tokens").await?).await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let t = thing_4;
                    call(world, "ruamel.yaml.scanner:xprintf", Args::new([t.clone()])).await?;
                }
                call(
                    world,
                    "ruamel.yaml.scanner:xprintf",
                    Args::new([world
                        .call(
                            &world.get(&this, "comments").await?,
                            "str_unprocessed",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?;
            }
        }
        world
            .call(
                &world.get(&this, "comments").await?,
                "assign_pre",
                Args::new([item(world, &world.get(&this, "tokens").await?, &Val::Int(0)).await?]),
            )
            .await?;
        world
            .call(
                &world.get(&this, "comments").await?,
                "assign_eol",
                Args::new([world.get(&this, "tokens").await?]),
            )
            .await?;
        Ok(Val::Bool(false))
    })
}

/// `ruamel.yaml.scanner:RoundTripScannerSC.scan_to_next_token`
fn round_trip_scanner_sc_scan_to_next_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let srp = world.get(&this, "reader.peek").await?;
        let srf = world.get(&this, "reader.forward").await?;
        if (equal(
            world,
            &world.get(&this, "reader.index").await?,
            &Val::Int(0),
        )
        .await?)
            && (equal(
                world,
                &world.call(&srp, "__call__", Args::default()).await?,
                &text("\u{feff}"),
            )
            .await?)
        {
            world.call(&srf, "__call__", Args::default()).await?;
        }
        let mut start_mark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        let mut found = Val::Bool(false);
        let mut comment_start_mark = Val::None;
        let mut comment = Val::None;
        let mut _unused = Val::None;
        while !world.is_true(&found).await? {
            while equal(
                world,
                &world.call(&srp, "__call__", Args::default()).await?,
                &text(" "),
            )
            .await?
            {
                world.call(&srf, "__call__", Args::default()).await?;
            }
            let mut ch = world.call(&srp, "__call__", Args::default()).await?;
            if equal(world, &ch, &text("#")).await? {
                comment_start_mark = world
                    .call(
                        &world.get(&this, "reader").await?,
                        "get_mark",
                        Args::default(),
                    )
                    .await?;
                comment = ch.clone();
                world.call(&srf, "__call__", Args::default()).await?;
                while !contains(
                    world,
                    &world.look_up("ruamel.yaml.scanner:_THE_END").await?,
                    &ch,
                )
                .await?
                {
                    ch = world.call(&srp, "__call__", Args::default()).await?;
                    if equal(world, &ch, &text("\u{0}")).await? {
                        comment = change(world, Op::Add, &comment, &text("\n")).await?;
                        break;
                    }
                    comment = change(world, Op::Add, &comment, &ch).await?;
                    world.call(&srf, "__call__", Args::default()).await?;
                }
                if equal(
                    world,
                    &world.get(&start_mark, "column").await?,
                    &Val::Int(0),
                )
                .await?
                {
                    world
                        .call(
                            &world.get(&this, "comments").await?,
                            "add_full_line_comment",
                            Args::new([
                                comment.clone(),
                                world.get(&comment_start_mark, "column").await?,
                                world.get(&comment_start_mark, "line").await?,
                            ]),
                        )
                        .await?;
                } else {
                    world
                        .call(
                            &world.get(&this, "comments").await?,
                            "add_eol_comment",
                            Args::new([
                                comment.clone(),
                                world.get(&comment_start_mark, "column").await?,
                                world.get(&comment_start_mark, "line").await?,
                            ]),
                        )
                        .await?;
                    comment = text("");
                }
                world
                    .call(&this, "scan_empty_or_full_line_comments", Args::default())
                    .await?;
                if !(world
                    .is_true(&world.get(&this, "flow_level").await?)
                    .await?)
                {
                    world
                        .set(&this, "allow_simple_key", Val::Bool(true))
                        .await?;
                }
                return Ok(Val::None);
            }
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(&this, "scan_line_break", Args::default())
                            .await?]),
                    )
                    .await?,
                )
                .await?
            {
                if !(world
                    .is_true(&world.get(&this, "flow_level").await?)
                    .await?)
                {
                    world
                        .set(&this, "allow_simple_key", Val::Bool(true))
                        .await?;
                }
                world
                    .call(&this, "scan_empty_or_full_line_comments", Args::default())
                    .await?;
                return Ok(Val::None);
            } else {
                found = Val::Bool(true);
            }
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:RoundTripScannerSC.scan_empty_or_full_line_comments`
fn round_trip_scanner_sc_scan_empty_or_full_line_comments(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut blmark = world
            .call(
                &world.get(&this, "reader").await?,
                "get_mark",
                Args::default(),
            )
            .await?;
        if !(equal(world, &world.get(&blmark, "column").await?, &Val::Int(0)).await?) {
            return Err(raised(
                world,
                &call(world, "builtins:AssertionError", Args::default()).await?,
            )
            .await);
        }
        let mut blanks = text("");
        let mut comment = Val::None;
        let mut mark = Val::None;
        let mut ch = world
            .call(&world.get(&this, "reader").await?, "peek", Args::default())
            .await?;
        loop {
            if contains(world, &text("\r\n\u{85}\u{2028}\u{2029}"), &ch).await? {
                if equal(
                    world,
                    &world
                        .call(
                            &world.get(&this, "reader").await?,
                            "prefix",
                            Args::new([Val::Int(2)]),
                        )
                        .await?,
                    &text("\r\n"),
                )
                .await?
                {
                    world
                        .call(
                            &world.get(&this, "reader").await?,
                            "forward",
                            Args::new([Val::Int(2)]),
                        )
                        .await?;
                } else {
                    world
                        .call(
                            &world.get(&this, "reader").await?,
                            "forward",
                            Args::default(),
                        )
                        .await?;
                }
                if !comment.is_none() {
                    comment = change(world, Op::Add, &comment, &text("\n")).await?;
                    world
                        .call(
                            &world.get(&this, "comments").await?,
                            "add_full_line_comment",
                            Args::new([
                                comment.clone(),
                                world.get(&mark, "column").await?,
                                world.get(&mark, "line").await?,
                            ]),
                        )
                        .await?;
                    comment = Val::None;
                } else {
                    blanks = change(world, Op::Add, &blanks, &text("\n")).await?;
                    world
                        .call(
                            &world.get(&this, "comments").await?,
                            "add_blank_line",
                            Args::new([
                                blanks.clone(),
                                world.get(&blmark, "column").await?,
                                world.get(&blmark, "line").await?,
                            ]),
                        )
                        .await?;
                }
                blanks = text("");
                blmark = world
                    .call(
                        &world.get(&this, "reader").await?,
                        "get_mark",
                        Args::default(),
                    )
                    .await?;
                ch = world
                    .call(&world.get(&this, "reader").await?, "peek", Args::default())
                    .await?;
                continue;
            }
            if comment.is_none() {
                if contains(world, &text(" \t"), &ch).await? {
                    blanks = change(world, Op::Add, &blanks, &ch).await?;
                } else if equal(world, &ch, &text("#")).await? {
                    mark = world
                        .call(
                            &world.get(&this, "reader").await?,
                            "get_mark",
                            Args::default(),
                        )
                        .await?;
                    comment = text("#");
                } else {
                    break;
                }
            } else {
                comment = change(world, Op::Add, &comment, &ch).await?;
            }
            world
                .call(
                    &world.get(&this, "reader").await?,
                    "forward",
                    Args::default(),
                )
                .await?;
            ch = world
                .call(&world.get(&this, "reader").await?, "peek", Args::default())
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scanner:RoundTripScannerSC.scan_block_scalar_ignored_line`
fn round_trip_scanner_sc_scan_block_scalar_ignored_line(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let start_mark = locals.take("start_mark");
        let srp = world.get(&this, "reader.peek").await?;
        let srf = world.get(&this, "reader.forward").await?;
        let mut _prefix = text("");
        let mut comment = Val::None;
        while equal(
            world,
            &world.call(&srp, "__call__", Args::default()).await?,
            &text(" "),
        )
        .await?
        {
            _prefix = change(
                world,
                Op::Add,
                &_prefix,
                &world.call(&srp, "__call__", Args::default()).await?,
            )
            .await?;
            world.call(&srf, "__call__", Args::default()).await?;
        }
        let mut mark = Val::None;
        if equal(
            world,
            &world.call(&srp, "__call__", Args::default()).await?,
            &text("#"),
        )
        .await?
        {
            comment = text("");
            mark = world
                .call(
                    &world.get(&this, "reader").await?,
                    "get_mark",
                    Args::default(),
                )
                .await?;
            while !contains(
                world,
                &world.look_up("ruamel.yaml.scanner:_THE_END").await?,
                &world.call(&srp, "__call__", Args::default()).await?,
            )
            .await?
            {
                comment = change(
                    world,
                    Op::Add,
                    &comment,
                    &world.call(&srp, "__call__", Args::default()).await?,
                )
                .await?;
                world.call(&srf, "__call__", Args::default()).await?;
            }
            comment = change(world, Op::Add, &comment, &text("\n")).await?;
        }
        let ch = world.call(&srp, "__call__", Args::default()).await?;
        if !contains(
            world,
            &world.look_up("ruamel.yaml.scanner:_THE_END").await?,
            &ch,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.scanner:ScannerError",
                    Args::new([
                        text("while scanning a block scalar"),
                        start_mark.clone(),
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("expected a comment or a line break, but found ");
                            shown_1 += &shown(world, &ch, 'r', "").await?;
                            Val::from(shown_1)
                        },
                        world
                            .call(
                                &world.get(&this, "reader").await?,
                                "get_mark",
                                Args::default(),
                            )
                            .await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        if !comment.is_none() {
            world
                .call(
                    &world.get(&this, "comments").await?,
                    "add_eol_comment",
                    Args::new([
                        comment.clone(),
                        world.get(&mark, "column").await?,
                        world.get(&mark, "line").await?,
                    ]),
                )
                .await?;
        }
        world
            .call(&this, "scan_line_break", Args::default())
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("ruamel.yaml.scanner:xprintf", xprintf),
    code!("ruamel.yaml.scanner:SimpleKey.__init__", simple_key_init),
    code!("ruamel.yaml.scanner:Scanner.__init__", scanner_init),
    code!("ruamel.yaml.scanner:Scanner.flow_level", scanner_flow_level),
    code!(
        "ruamel.yaml.scanner:Scanner.reset_scanner",
        scanner_reset_scanner
    ),
    code!("ruamel.yaml.scanner:Scanner.reader", scanner_reader),
    code!(
        "ruamel.yaml.scanner:Scanner.scanner_processing_version",
        scanner_scanner_processing_version
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.check_token",
        scanner_check_token
    ),
    code!("ruamel.yaml.scanner:Scanner.peek_token", scanner_peek_token),
    code!("ruamel.yaml.scanner:Scanner.get_token", scanner_get_token),
    code!(
        "ruamel.yaml.scanner:Scanner.need_more_tokens",
        scanner_need_more_tokens
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.fetch_comment",
        scanner_fetch_comment
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.fetch_more_tokens",
        scanner_fetch_more_tokens
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.next_possible_simple_key",
        scanner_next_possible_simple_key
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.stale_possible_simple_keys",
        scanner_stale_possible_simple_keys
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.save_possible_simple_key",
        scanner_save_possible_simple_key
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.remove_possible_simple_key",
        scanner_remove_possible_simple_key
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.unwind_indent",
        scanner_unwind_indent
    ),
    code!("ruamel.yaml.scanner:Scanner.add_indent", scanner_add_indent),
    code!(
        "ruamel.yaml.scanner:Scanner.fetch_stream_start",
        scanner_fetch_stream_start
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.fetch_stream_end",
        scanner_fetch_stream_end
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.fetch_directive",
        scanner_fetch_directive
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.fetch_document_start",
        scanner_fetch_document_start
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.fetch_document_end",
        scanner_fetch_document_end
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.fetch_document_indicator",
        scanner_fetch_document_indicator
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.fetch_flow_sequence_start",
        scanner_fetch_flow_sequence_start
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.fetch_flow_mapping_start",
        scanner_fetch_flow_mapping_start
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.fetch_flow_collection_start",
        scanner_fetch_flow_collection_start
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.fetch_flow_sequence_end",
        scanner_fetch_flow_sequence_end
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.fetch_flow_mapping_end",
        scanner_fetch_flow_mapping_end
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.fetch_flow_collection_end",
        scanner_fetch_flow_collection_end
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.fetch_flow_entry",
        scanner_fetch_flow_entry
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.fetch_block_entry",
        scanner_fetch_block_entry
    ),
    code!("ruamel.yaml.scanner:Scanner.fetch_key", scanner_fetch_key),
    code!(
        "ruamel.yaml.scanner:Scanner.fetch_value",
        scanner_fetch_value
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.fetch_alias",
        scanner_fetch_alias
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.fetch_anchor",
        scanner_fetch_anchor
    ),
    code!("ruamel.yaml.scanner:Scanner.fetch_tag", scanner_fetch_tag),
    code!(
        "ruamel.yaml.scanner:Scanner.fetch_literal",
        scanner_fetch_literal
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.fetch_folded",
        scanner_fetch_folded
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.fetch_block_scalar",
        scanner_fetch_block_scalar
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.fetch_single",
        scanner_fetch_single
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.fetch_double",
        scanner_fetch_double
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.fetch_flow_scalar",
        scanner_fetch_flow_scalar
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.fetch_plain",
        scanner_fetch_plain
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.check_directive",
        scanner_check_directive
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.check_document_start",
        scanner_check_document_start
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.check_document_end",
        scanner_check_document_end
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.check_block_entry",
        scanner_check_block_entry
    ),
    code!("ruamel.yaml.scanner:Scanner.check_key", scanner_check_key),
    code!(
        "ruamel.yaml.scanner:Scanner.check_value",
        scanner_check_value
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.check_plain",
        scanner_check_plain
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.scan_to_next_token",
        scanner_scan_to_next_token
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.scan_directive",
        scanner_scan_directive
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.scan_directive_name",
        scanner_scan_directive_name
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.scan_yaml_directive_value",
        scanner_scan_yaml_directive_value
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.scan_yaml_directive_number",
        scanner_scan_yaml_directive_number
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.scan_tag_directive_value",
        scanner_scan_tag_directive_value
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.scan_tag_directive_handle",
        scanner_scan_tag_directive_handle
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.scan_tag_directive_prefix",
        scanner_scan_tag_directive_prefix
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.scan_directive_ignored_line",
        scanner_scan_directive_ignored_line
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.scan_anchor",
        scanner_scan_anchor
    ),
    code!("ruamel.yaml.scanner:Scanner.scan_tag", scanner_scan_tag),
    code!(
        "ruamel.yaml.scanner:Scanner.scan_block_scalar",
        scanner_scan_block_scalar
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.scan_block_scalar_indicators",
        scanner_scan_block_scalar_indicators
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.scan_block_scalar_ignored_line",
        scanner_scan_block_scalar_ignored_line
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.scan_block_scalar_indentation",
        scanner_scan_block_scalar_indentation
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.scan_block_scalar_breaks",
        scanner_scan_block_scalar_breaks
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.scan_flow_scalar",
        scanner_scan_flow_scalar
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.scan_flow_scalar_non_spaces",
        scanner_scan_flow_scalar_non_spaces
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.scan_flow_scalar_spaces",
        scanner_scan_flow_scalar_spaces
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.scan_flow_scalar_breaks",
        scanner_scan_flow_scalar_breaks
    ),
    code!("ruamel.yaml.scanner:Scanner.scan_plain", scanner_scan_plain),
    code!(
        "ruamel.yaml.scanner:Scanner.scan_plain_spaces",
        scanner_scan_plain_spaces
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.scan_tag_handle",
        scanner_scan_tag_handle
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.scan_tag_uri",
        scanner_scan_tag_uri
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.scan_uri_escapes",
        scanner_scan_uri_escapes
    ),
    code!(
        "ruamel.yaml.scanner:Scanner.scan_line_break",
        scanner_scan_line_break
    ),
    code!(
        "ruamel.yaml.scanner:RoundTripScanner.check_token",
        round_trip_scanner_check_token
    ),
    code!(
        "ruamel.yaml.scanner:RoundTripScanner.peek_token",
        round_trip_scanner_peek_token
    ),
    code!(
        "ruamel.yaml.scanner:RoundTripScanner._gather_comments",
        round_trip_scanner_gather_comments
    ),
    code!(
        "ruamel.yaml.scanner:RoundTripScanner.get_token",
        round_trip_scanner_get_token
    ),
    code!(
        "ruamel.yaml.scanner:RoundTripScanner.fetch_comment",
        round_trip_scanner_fetch_comment
    ),
    code!(
        "ruamel.yaml.scanner:RoundTripScanner.scan_to_next_token",
        round_trip_scanner_scan_to_next_token
    ),
    code!(
        "ruamel.yaml.scanner:RoundTripScanner.scan_line_break",
        round_trip_scanner_scan_line_break
    ),
    code!(
        "ruamel.yaml.scanner:RoundTripScanner.scan_block_scalar",
        round_trip_scanner_scan_block_scalar
    ),
    code!(
        "ruamel.yaml.scanner:RoundTripScanner.scan_uri_escapes",
        round_trip_scanner_scan_uri_escapes
    ),
    code!(
        "ruamel.yaml.scanner:CommentBase.__init__",
        comment_base_init
    ),
    code!(
        "ruamel.yaml.scanner:CommentBase.set_used",
        comment_base_set_used
    ),
    code!(
        "ruamel.yaml.scanner:CommentBase.set_assigned",
        comment_base_set_assigned
    ),
    code!("ruamel.yaml.scanner:CommentBase.__str__", comment_base_str),
    code!(
        "ruamel.yaml.scanner:CommentBase.__repr__",
        comment_base_repr
    ),
    code!("ruamel.yaml.scanner:CommentBase.info", comment_base_info),
    code!("ruamel.yaml.scanner:EOLComment.__init__", eolcomment_init),
    code!(
        "ruamel.yaml.scanner:FullLineComment.__init__",
        full_line_comment_init
    ),
    code!(
        "ruamel.yaml.scanner:BlankLineComment.__init__",
        blank_line_comment_init
    ),
    code!(
        "ruamel.yaml.scanner:ScannedComments.__init__",
        scanned_comments_init
    ),
    code!(
        "ruamel.yaml.scanner:ScannedComments.add_eol_comment",
        scanned_comments_add_eol_comment
    ),
    code!(
        "ruamel.yaml.scanner:ScannedComments.add_blank_line",
        scanned_comments_add_blank_line
    ),
    code!(
        "ruamel.yaml.scanner:ScannedComments.add_full_line_comment",
        scanned_comments_add_full_line_comment
    ),
    code!(
        "ruamel.yaml.scanner:ScannedComments.__getitem__",
        scanned_comments_getitem
    ),
    code!(
        "ruamel.yaml.scanner:ScannedComments.__str__",
        scanned_comments_str
    ),
    code!(
        "ruamel.yaml.scanner:ScannedComments.last",
        scanned_comments_last
    ),
    code!(
        "ruamel.yaml.scanner:ScannedComments.any_unprocessed",
        scanned_comments_any_unprocessed
    ),
    code!(
        "ruamel.yaml.scanner:ScannedComments.unprocessed",
        scanned_comments_unprocessed
    ),
    code!(
        "ruamel.yaml.scanner:ScannedComments.assign_pre",
        scanned_comments_assign_pre
    ),
    code!(
        "ruamel.yaml.scanner:ScannedComments.assign_eol",
        scanned_comments_assign_eol
    ),
    code!(
        "ruamel.yaml.scanner:ScannedComments.assign_post",
        scanned_comments_assign_post
    ),
    code!(
        "ruamel.yaml.scanner:ScannedComments.str_unprocessed",
        scanned_comments_str_unprocessed
    ),
    code!(
        "ruamel.yaml.scanner:RoundTripScannerSC.__init__",
        round_trip_scanner_sc_init
    ),
    code!(
        "ruamel.yaml.scanner:RoundTripScannerSC.get_token",
        round_trip_scanner_sc_get_token
    ),
    code!(
        "ruamel.yaml.scanner:RoundTripScannerSC.need_more_tokens",
        round_trip_scanner_sc_need_more_tokens
    ),
    code!(
        "ruamel.yaml.scanner:RoundTripScannerSC.scan_to_next_token",
        round_trip_scanner_sc_scan_to_next_token
    ),
    code!(
        "ruamel.yaml.scanner:RoundTripScannerSC.scan_empty_or_full_line_comments",
        round_trip_scanner_sc_scan_empty_or_full_line_comments
    ),
    code!(
        "ruamel.yaml.scanner:RoundTripScannerSC.scan_block_scalar_ignored_line",
        round_trip_scanner_sc_scan_block_scalar_ignored_line
    ),
];
