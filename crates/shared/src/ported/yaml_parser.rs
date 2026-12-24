//! `ruamel.yaml.parser` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `ruamel.yaml.parser:xprintf`
fn xprintf(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let kw = locals.take("kw");
        return call(
            world,
            "ruamel.yaml.parser:nprintf",
            Args::default()
                .all(&args_, world)
                .await?
                .all_named(&kw, world)
                .await?,
        )
        .await;
    })
}

/// `ruamel.yaml.parser:Parser.__init__`
fn parser_init(mut locals: Locals) -> BoxFuture<'static, Result> {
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
                    text("_parser"),
                    Val::None,
                ]),
            )
            .await?
            .is_none())
        {
            let new_1 = this.clone();
            world
                .set(&world.get(&this, "loader").await?, "_parser", new_1)
                .await?;
        }
        world.call(&this, "reset_parser", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.parser:Parser.reset_parser`
fn parser_reset_parser(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let value_1 = Val::None;
        world.set(&this, "current_event", value_1.clone()).await?;
        world.set(&this, "last_event", value_1.clone()).await?;
        world
            .set(&this, "tag_handles", NewDict::default().done())
            .await?;
        world.set(&this, "states", list(vec![])).await?;
        world.set(&this, "marks", list(vec![])).await?;
        world
            .set(
                &this,
                "state",
                world.get(&this, "parse_stream_start").await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.parser:Parser.dispose`
fn parser_dispose(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.call(&this, "reset_parser", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.parser:Parser.scanner`
fn parser_scanner(mut locals: Locals) -> BoxFuture<'static, Result> {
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
            return world.get(&this, "loader.scanner").await;
        }
        world.get(&this, "loader._scanner").await
    })
}

/// `ruamel.yaml.parser:Parser.resolver`
fn parser_resolver(mut locals: Locals) -> BoxFuture<'static, Result> {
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
            return world.get(&this, "loader.resolver").await;
        }
        world.get(&this, "loader._resolver").await
    })
}

/// `ruamel.yaml.parser:Parser.check_event`
fn parser_check_event(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let choices = locals.take("choices");
        if world.get(&this, "current_event").await?.is_none() {
            if world.is_true(&world.get(&this, "state").await?).await? {
                world
                    .set(
                        &this,
                        "current_event",
                        world.call(&this, "state", Args::default()).await?,
                    )
                    .await?;
            }
        }
        if !world.get(&this, "current_event").await?.is_none() {
            if !world.is_true(&choices).await? {
                return Ok(Val::Bool(true));
            }
            let mut each_1 = Each::of(world, &choices).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let choice = thing_2;
                if world
                    .is_instance(&world.get(&this, "current_event").await?, &choice)
                    .await?
                {
                    return Ok(Val::Bool(true));
                }
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `ruamel.yaml.parser:Parser.peek_event`
fn parser_peek_event(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.get(&this, "current_event").await?.is_none() {
            if world.is_true(&world.get(&this, "state").await?).await? {
                world
                    .set(
                        &this,
                        "current_event",
                        world.call(&this, "state", Args::default()).await?,
                    )
                    .await?;
            }
        }
        world.get(&this, "current_event").await
    })
}

/// `ruamel.yaml.parser:Parser.get_event`
fn parser_get_event(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.get(&this, "current_event").await?.is_none() {
            if world.is_true(&world.get(&this, "state").await?).await? {
                world
                    .set(
                        &this,
                        "current_event",
                        world.call(&this, "state", Args::default()).await?,
                    )
                    .await?;
            }
        }
        let value_1 = world.get(&this, "current_event").await?;
        world.set(&this, "last_event", value_1.clone()).await?;
        let value = value_1.clone();
        world.set(&this, "current_event", Val::None).await?;
        Ok(value.clone())
    })
}

/// `ruamel.yaml.parser:Parser.parse_stream_start`
fn parser_parse_stream_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let token = world
            .call(
                &world.get(&this, "scanner").await?,
                "get_token",
                Args::default(),
            )
            .await?;
        world
            .call(&this, "move_token_comment", Args::new([token.clone()]))
            .await?;
        let event = call(
            world,
            "ruamel.yaml.parser:StreamStartEvent",
            Args::new([
                world.get(&token, "start_mark").await?,
                world.get(&token, "end_mark").await?,
            ])
            .with("encoding", world.get(&token, "encoding").await?),
        )
        .await?;
        world
            .set(
                &this,
                "state",
                world.get(&this, "parse_implicit_document_start").await?,
            )
            .await?;
        Ok(event.clone())
    })
}

/// `ruamel.yaml.parser:Parser.parse_implicit_document_start`
fn parser_parse_implicit_document_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "scanner").await?,
                        "check_token",
                        Args::new([
                            world.look_up("ruamel.yaml.parser:DirectiveToken").await?,
                            world
                                .look_up("ruamel.yaml.parser:DocumentStartToken")
                                .await?,
                            world.look_up("ruamel.yaml.parser:StreamEndToken").await?,
                        ]),
                    )
                    .await?,
            )
            .await?)
        {
            world
                .set(
                    &this,
                    "tag_handles",
                    world.get(&this, "DEFAULT_TAGS").await?,
                )
                .await?;
            let token = world
                .call(
                    &world.get(&this, "scanner").await?,
                    "peek_token",
                    Args::default(),
                )
                .await?;
            let value_1 = world.get(&token, "start_mark").await?;
            let start_mark = value_1.clone();
            let end_mark = value_1.clone();
            let event = call(
                world,
                "ruamel.yaml.parser:DocumentStartEvent",
                Args::new([start_mark.clone(), end_mark.clone()])
                    .with("explicit", Val::Bool(false)),
            )
            .await?;
            world
                .call(
                    &world.get(&this, "states").await?,
                    "append",
                    Args::new([world.get(&this, "parse_document_end").await?]),
                )
                .await?;
            world
                .set(&this, "state", world.get(&this, "parse_block_node").await?)
                .await?;
            return Ok(event.clone());
        } else {
            return world
                .call(&this, "parse_document_start", Args::default())
                .await;
        }
    })
}

/// `ruamel.yaml.parser:Parser.parse_document_start`
fn parser_parse_document_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        while world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "scanner").await?,
                        "check_token",
                        Args::new([world.look_up("ruamel.yaml.parser:DocumentEndToken").await?]),
                    )
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &world.get(&this, "scanner").await?,
                    "get_token",
                    Args::default(),
                )
                .await?;
        }
        let mut event = Val::None;
        if !(world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "scanner").await?,
                        "check_token",
                        Args::new([world.look_up("ruamel.yaml.parser:StreamEndToken").await?]),
                    )
                    .await?,
            )
            .await?)
        {
            let [part_1, part_2] = unpack(
                world,
                &world
                    .call(&this, "process_directives", Args::default())
                    .await?,
            )
            .await?;
            let version = part_1;
            let tags = part_2;
            if !(world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "check_token",
                            Args::new([world
                                .look_up("ruamel.yaml.parser:DocumentStartToken")
                                .await?]),
                        )
                        .await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "ruamel.yaml.parser:ParserError",
                        Args::new([
                            Val::None,
                            Val::None,
                            {
                                let mut shown_3 = String::new();
                                shown_3.push_str("expected '<document start>', but found ");
                                shown_3 += &shown(
                                    world,
                                    &Val::tuple([world
                                        .get(
                                            &world
                                                .call(
                                                    &world.get(&this, "scanner").await?,
                                                    "peek_token",
                                                    Args::default(),
                                                )
                                                .await?,
                                            "id",
                                        )
                                        .await?]),
                                    'r',
                                    "",
                                )
                                .await?;
                                Val::from(shown_3)
                            },
                            world
                                .get(
                                    &world
                                        .call(
                                            &world.get(&this, "scanner").await?,
                                            "peek_token",
                                            Args::default(),
                                        )
                                        .await?,
                                    "start_mark",
                                )
                                .await?,
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            let token = world
                .call(
                    &world.get(&this, "scanner").await?,
                    "get_token",
                    Args::default(),
                )
                .await?;
            let start_mark = world.get(&token, "start_mark").await?;
            let end_mark = world.get(&token, "end_mark").await?;
            event = call(
                world,
                "ruamel.yaml.parser:DocumentStartEvent",
                Args::new([start_mark.clone(), end_mark.clone()])
                    .with("explicit", Val::Bool(true))
                    .with("version", version.clone())
                    .with("tags", tags.clone())
                    .with("comment", world.get(&token, "comment").await?),
            )
            .await?;
            world
                .call(
                    &world.get(&this, "states").await?,
                    "append",
                    Args::new([world.get(&this, "parse_document_end").await?]),
                )
                .await?;
            world
                .set(
                    &this,
                    "state",
                    world.get(&this, "parse_document_content").await?,
                )
                .await?;
        } else {
            let token = world
                .call(
                    &world.get(&this, "scanner").await?,
                    "get_token",
                    Args::default(),
                )
                .await?;
            event = call(
                world,
                "ruamel.yaml.parser:StreamEndEvent",
                Args::new([
                    world.get(&token, "start_mark").await?,
                    world.get(&token, "end_mark").await?,
                ])
                .with("comment", world.get(&token, "comment").await?),
            )
            .await?;
            if !(!(world.is_true(&world.get(&this, "states").await?).await?)) {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
            if !(!(world.is_true(&world.get(&this, "marks").await?).await?)) {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
            world.set(&this, "state", Val::None).await?;
        }
        Ok(event.clone())
    })
}

/// `ruamel.yaml.parser:Parser.parse_document_end`
fn parser_parse_document_end(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut token = world
            .call(
                &world.get(&this, "scanner").await?,
                "peek_token",
                Args::default(),
            )
            .await?;
        let value_1 = world.get(&token, "start_mark").await?;
        let start_mark = value_1.clone();
        let mut end_mark = value_1.clone();
        let mut explicit = Val::Bool(false);
        if world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "scanner").await?,
                        "check_token",
                        Args::new([world.look_up("ruamel.yaml.parser:DocumentEndToken").await?]),
                    )
                    .await?,
            )
            .await?
        {
            token = world
                .call(
                    &world.get(&this, "scanner").await?,
                    "get_token",
                    Args::default(),
                )
                .await?;
            let pt = world
                .call(
                    &world.get(&this, "scanner").await?,
                    "peek_token",
                    Args::default(),
                )
                .await?;
            if !(world
                .is_instance(
                    &pt,
                    &world.look_up("ruamel.yaml.parser:StreamEndToken").await?,
                )
                .await?)
                && (equal(
                    world,
                    &world.get(&token, "end_mark.line").await?,
                    &world.get(&pt, "start_mark.line").await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "ruamel.yaml.parser:ParserError",
                        Args::new([
                            Val::None,
                            Val::None,
                            {
                                let mut shown_2 = String::new();
                                shown_2.push_str(
                                    "found non-comment content after document end marker, ",
                                );
                                shown_2 += &shown(
                                    world,
                                    &Val::tuple([world
                                        .get(
                                            &world
                                                .call(
                                                    &world.get(&this, "scanner").await?,
                                                    "peek_token",
                                                    Args::default(),
                                                )
                                                .await?,
                                            "id",
                                        )
                                        .await?]),
                                    'r',
                                    "",
                                )
                                .await?;
                                Val::from(shown_2)
                            },
                            world
                                .get(
                                    &world
                                        .call(
                                            &world.get(&this, "scanner").await?,
                                            "peek_token",
                                            Args::default(),
                                        )
                                        .await?,
                                    "start_mark",
                                )
                                .await?,
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            end_mark = world.get(&token, "end_mark").await?;
            explicit = Val::Bool(true);
        }
        let event = call(
            world,
            "ruamel.yaml.parser:DocumentEndEvent",
            Args::new([start_mark.clone(), end_mark.clone()]).with("explicit", explicit.clone()),
        )
        .await?;
        if equal(
            world,
            &world.get(&this, "resolver.processing_version").await?,
            &Val::tuple([Val::Int(1), Val::Int(1)]),
        )
        .await?
        {
            world
                .set(
                    &this,
                    "state",
                    world.get(&this, "parse_document_start").await?,
                )
                .await?;
        } else if world.is_true(&explicit).await? {
            world
                .set(
                    &this,
                    "state",
                    world.get(&this, "parse_implicit_document_start").await?,
                )
                .await?;
        } else {
            world
                .set(
                    &this,
                    "state",
                    world.get(&this, "parse_document_start").await?,
                )
                .await?;
        }
        Ok(event.clone())
    })
}

/// `ruamel.yaml.parser:Parser.parse_document_content`
fn parser_parse_document_content(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "scanner").await?,
                        "check_token",
                        Args::new([
                            world.look_up("ruamel.yaml.parser:DirectiveToken").await?,
                            world
                                .look_up("ruamel.yaml.parser:DocumentStartToken")
                                .await?,
                            world.look_up("ruamel.yaml.parser:DocumentEndToken").await?,
                            world.look_up("ruamel.yaml.parser:StreamEndToken").await?,
                        ]),
                    )
                    .await?,
            )
            .await?
        {
            let event = world
                .call(
                    &this,
                    "process_empty_scalar",
                    Args::new([world
                        .get(
                            &world
                                .call(
                                    &world.get(&this, "scanner").await?,
                                    "peek_token",
                                    Args::default(),
                                )
                                .await?,
                            "start_mark",
                        )
                        .await?]),
                )
                .await?;
            world
                .set(
                    &this,
                    "state",
                    world
                        .call(&world.get(&this, "states").await?, "pop", Args::default())
                        .await?,
                )
                .await?;
            return Ok(event.clone());
        } else {
            return world.call(&this, "parse_block_node", Args::default()).await;
        }
    })
}

/// `ruamel.yaml.parser:Parser.process_directives`
fn parser_process_directives(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut yaml_version = Val::None;
        world
            .set(&this, "tag_handles", NewDict::default().done())
            .await?;
        let mut major = Val::None;
        let mut _minor = Val::None;
        let mut handle = Val::None;
        let mut prefix = Val::None;
        while world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "scanner").await?,
                        "check_token",
                        Args::new([world.look_up("ruamel.yaml.parser:DirectiveToken").await?]),
                    )
                    .await?,
            )
            .await?
        {
            let token = world
                .call(
                    &world.get(&this, "scanner").await?,
                    "get_token",
                    Args::default(),
                )
                .await?;
            if equal(world, &world.get(&token, "name").await?, &text("YAML")).await? {
                if !yaml_version.is_none() {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "ruamel.yaml.parser:ParserError",
                            Args::new([
                                Val::None,
                                Val::None,
                                text("found duplicate YAML directive"),
                                world.get(&token, "start_mark").await?,
                            ]),
                        )
                        .await?,
                    )
                    .await);
                }
                let [part_1, part_2] = unpack(world, &world.get(&token, "value").await?).await?;
                major = part_1;
                _minor = part_2;
                if !equal(world, &major, &Val::Int(1)).await? {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "ruamel.yaml.parser:ParserError",
                            Args::new([
                                Val::None,
                                Val::None,
                                text("found incompatible YAML document (version 1.* is required)"),
                                world.get(&token, "start_mark").await?,
                            ]),
                        )
                        .await?,
                    )
                    .await);
                }
                yaml_version = world.get(&token, "value").await?;
            } else if equal(world, &world.get(&token, "name").await?, &text("TAG")).await? {
                let [part_3, part_4] = unpack(world, &world.get(&token, "value").await?).await?;
                handle = part_3;
                prefix = part_4;
                if contains(world, &world.get(&this, "tag_handles").await?, &handle).await? {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "ruamel.yaml.parser:ParserError",
                            Args::new([
                                Val::None,
                                Val::None,
                                {
                                    let mut shown_5 = String::new();
                                    shown_5.push_str("duplicate tag handle ");
                                    shown_5 += &shown(world, &handle, 'r', "").await?;
                                    Val::from(shown_5)
                                },
                                world.get(&token, "start_mark").await?,
                            ]),
                        )
                        .await?,
                    )
                    .await);
                }
                let new_6 = prefix.clone();
                put_item(
                    world,
                    &world.get(&this, "tag_handles").await?,
                    &handle,
                    new_6,
                )
                .await?;
            }
        }
        let mut value = Val::None;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:bool",
                    Args::new([world.get(&this, "tag_handles").await?]),
                )
                .await?,
            )
            .await?
        {
            value = Val::tuple([
                yaml_version.clone(),
                world
                    .call(
                        &world.get(&this, "tag_handles").await?,
                        "copy",
                        Args::default(),
                    )
                    .await?,
            ]);
        } else {
            value = Val::tuple([yaml_version.clone(), Val::None]);
        }
        if (!world.get(&this, "loader").await?.is_none())
            && world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([world.get(&this, "loader").await?, text("tags")]),
                    )
                    .await?,
                )
                .await?
        {
            let new_7 = yaml_version.clone();
            world
                .set(&world.get(&this, "loader").await?, "version", new_7)
                .await?;
            if world.get(&this, "loader.tags").await?.is_none() {
                let new_8 = NewDict::default().done();
                world
                    .set(&world.get(&this, "loader").await?, "tags", new_8)
                    .await?;
            }
            let mut each_9 = Each::of(world, &world.get(&this, "tag_handles").await?).await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let k = thing_10;
                let new_11 = item(world, &world.get(&this, "tag_handles").await?, &k).await?;
                put_item(world, &world.get(&this, "loader.tags").await?, &k, new_11).await?;
                world
                    .call(
                        &world
                            .get(
                                &item(
                                    world,
                                    &world.get(&this, "loader.doc_infos").await?,
                                    &Val::Int(-1),
                                )
                                .await?,
                                "tags",
                            )
                            .await?,
                        "append",
                        Args::new([Val::tuple([
                            k.clone(),
                            item(world, &world.get(&this, "tag_handles").await?, &k).await?,
                        ])]),
                    )
                    .await?;
            }
        }
        let mut each_12 = Each::of(world, &world.get(&this, "DEFAULT_TAGS").await?).await?;
        while let Some(thing_13) = each_12.next(world).await? {
            let key = thing_13;
            if !contains(world, &world.get(&this, "tag_handles").await?, &key).await? {
                let new_14 = item(world, &world.get(&this, "DEFAULT_TAGS").await?, &key).await?;
                put_item(world, &world.get(&this, "tag_handles").await?, &key, new_14).await?;
            }
        }
        Ok(value.clone())
    })
}

/// `ruamel.yaml.parser:Parser.parse_block_node`
fn parser_parse_block_node(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "parse_node",
                Args::default().with("block", Val::Bool(true)),
            )
            .await
    })
}

/// `ruamel.yaml.parser:Parser.parse_flow_node`
fn parser_parse_flow_node(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.call(&this, "parse_node", Args::default()).await
    })
}

/// `ruamel.yaml.parser:Parser.parse_block_node_or_indentless_sequence`
fn parser_parse_block_node_or_indentless_sequence(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "parse_node",
                Args::default()
                    .with("block", Val::Bool(true))
                    .with("indentless_sequence", Val::Bool(true)),
            )
            .await
    })
}

/// `ruamel.yaml.parser:Parser.select_tag_transform`
fn parser_select_tag_transform(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tag = locals.take("tag");
        if tag.is_none() {
            return Ok(Val::None);
        }
        world
            .call(&tag, "select_transform", Args::new([Val::Bool(false)]))
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.parser:Parser.parse_node`
fn parser_parse_node(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let block_ = locals.take("block");
        let indentless_sequence = locals.take("indentless_sequence");
        let mut token = Val::None;
        let mut event = Val::None;
        if world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "scanner").await?,
                        "check_token",
                        Args::new([world.look_up("ruamel.yaml.parser:AliasToken").await?]),
                    )
                    .await?,
            )
            .await?
        {
            token = world
                .call(
                    &world.get(&this, "scanner").await?,
                    "get_token",
                    Args::default(),
                )
                .await?;
            event = call(
                world,
                "ruamel.yaml.parser:AliasEvent",
                Args::new([
                    world.get(&token, "value").await?,
                    world.get(&token, "start_mark").await?,
                    world.get(&token, "end_mark").await?,
                ]),
            )
            .await?;
            world
                .set(
                    &this,
                    "state",
                    world
                        .call(&world.get(&this, "states").await?, "pop", Args::default())
                        .await?,
                )
                .await?;
            return Ok(event.clone());
        }
        let mut anchor = Val::None;
        let mut tag = Val::None;
        let value_1 = Val::None;
        let mut start_mark = value_1.clone();
        let mut end_mark = value_1.clone();
        let mut tag_mark = value_1.clone();
        if world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "scanner").await?,
                        "check_token",
                        Args::new([world.look_up("ruamel.yaml.parser:AnchorToken").await?]),
                    )
                    .await?,
            )
            .await?
        {
            token = world
                .call(
                    &world.get(&this, "scanner").await?,
                    "get_token",
                    Args::default(),
                )
                .await?;
            world
                .call(&this, "move_token_comment", Args::new([token.clone()]))
                .await?;
            start_mark = world.get(&token, "start_mark").await?;
            end_mark = world.get(&token, "end_mark").await?;
            anchor = world.get(&token, "value").await?;
            if world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "check_token",
                            Args::new([world.look_up("ruamel.yaml.parser:TagToken").await?]),
                        )
                        .await?,
                )
                .await?
            {
                token = world
                    .call(
                        &world.get(&this, "scanner").await?,
                        "get_token",
                        Args::default(),
                    )
                    .await?;
                tag_mark = world.get(&token, "start_mark").await?;
                end_mark = world.get(&token, "end_mark").await?;
                tag = call(
                    world,
                    "ruamel.yaml.parser:Tag",
                    Args::default()
                        .with(
                            "handle",
                            item(world, &world.get(&token, "value").await?, &Val::Int(0)).await?,
                        )
                        .with(
                            "suffix",
                            item(world, &world.get(&token, "value").await?, &Val::Int(1)).await?,
                        )
                        .with("handles", world.get(&this, "tag_handles").await?),
                )
                .await?;
            }
        } else if world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "scanner").await?,
                        "check_token",
                        Args::new([world.look_up("ruamel.yaml.parser:TagToken").await?]),
                    )
                    .await?,
            )
            .await?
        {
            token = world
                .call(
                    &world.get(&this, "scanner").await?,
                    "get_token",
                    Args::default(),
                )
                .await?;
            let mut done_2 = block(async {
                world
                    .call(&this, "move_token_comment", Args::new([token.clone()]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_3) = &done_2 {
                let error_3 = error_3.clone();
                if takes(
                    world,
                    &error_3,
                    &world.name("builtins:NotImplementedError")?,
                )
                .await?
                {
                    done_2 = block(async { Ok(Flow::Next) }).await;
                }
            }
            done_2?;
            let value_4 = world.get(&token, "start_mark").await?;
            start_mark = value_4.clone();
            tag_mark = value_4.clone();
            end_mark = world.get(&token, "end_mark").await?;
            tag = call(
                world,
                "ruamel.yaml.parser:Tag",
                Args::default()
                    .with(
                        "handle",
                        item(world, &world.get(&token, "value").await?, &Val::Int(0)).await?,
                    )
                    .with(
                        "suffix",
                        item(world, &world.get(&token, "value").await?, &Val::Int(1)).await?,
                    )
                    .with("handles", world.get(&this, "tag_handles").await?),
            )
            .await?;
            if world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "check_token",
                            Args::new([world.look_up("ruamel.yaml.parser:AnchorToken").await?]),
                        )
                        .await?,
                )
                .await?
            {
                token = world
                    .call(
                        &world.get(&this, "scanner").await?,
                        "get_token",
                        Args::default(),
                    )
                    .await?;
                let value_5 = world.get(&token, "start_mark").await?;
                start_mark = value_5.clone();
                tag_mark = value_5.clone();
                end_mark = world.get(&token, "end_mark").await?;
                anchor = world.get(&token, "value").await?;
            }
        }
        if !tag.is_none() {
            world
                .call(&this, "select_tag_transform", Args::new([tag.clone()]))
                .await?;
            if world
                .is_true(&world.call(&tag, "check_handle", Args::default()).await?)
                .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "ruamel.yaml.parser:ParserError",
                        Args::new([
                            text("while parsing a node"),
                            start_mark.clone(),
                            {
                                let mut shown_6 = String::new();
                                shown_6.push_str("found undefined tag handle ");
                                shown_6 +=
                                    &shown(world, &world.get(&tag, "handle").await?, 'r', "")
                                        .await?;
                                Val::from(shown_6)
                            },
                            tag_mark.clone(),
                        ]),
                    )
                    .await?,
                )
                .await);
            }
        }
        if start_mark.is_none() {
            let value_7 = world
                .get(
                    &world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "peek_token",
                            Args::default(),
                        )
                        .await?,
                    "start_mark",
                )
                .await?;
            start_mark = value_7.clone();
            end_mark = value_7.clone();
        }
        event = Val::None;
        let implicit = Val::Bool(
            tag.is_none()
                || (equal(
                    world,
                    &call(world, "builtins:str", Args::new([tag.clone()])).await?,
                    &text("!"),
                )
                .await?),
        );
        let mut comment = Val::None;
        let mut pt = Val::None;
        if world.is_true(&indentless_sequence).await?
            && world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "check_token",
                            Args::new([world
                                .look_up("ruamel.yaml.parser:BlockEntryToken")
                                .await?]),
                        )
                        .await?,
                )
                .await?
        {
            comment = Val::None;
            pt = world
                .call(
                    &world.get(&this, "scanner").await?,
                    "peek_token",
                    Args::default(),
                )
                .await?;
            if world.is_true(&world.get(&this, "loader").await?).await?
                && (world.get(&this, "loader.comment_handling").await?.is_none())
            {
                if world.is_true(&world.get(&pt, "comment").await?).await?
                    && world
                        .is_true(
                            &item(world, &world.get(&pt, "comment").await?, &Val::Int(0)).await?,
                        )
                        .await?
                {
                    comment = list(vec![
                        item(world, &world.get(&pt, "comment").await?, &Val::Int(0)).await?,
                        list(vec![]),
                    ]);
                    let new_8 = Val::None;
                    put_item(
                        world,
                        &world.get(&pt, "comment").await?,
                        &Val::Int(0),
                        new_8,
                    )
                    .await?;
                } else if world.is_true(&world.get(&pt, "comment").await?).await?
                    && (item(world, &world.get(&pt, "comment").await?, &Val::Int(0))
                        .await?
                        .is_none())
                    && world
                        .is_true(
                            &item(world, &world.get(&pt, "comment").await?, &Val::Int(1)).await?,
                        )
                        .await?
                {
                    comment = list(vec![
                        Val::None,
                        item(world, &world.get(&pt, "comment").await?, &Val::Int(1)).await?,
                    ]);
                    let new_9 = Val::None;
                    put_item(
                        world,
                        &world.get(&pt, "comment").await?,
                        &Val::Int(1),
                        new_9,
                    )
                    .await?;
                }
            } else if world.is_true(&world.get(&this, "loader").await?).await? {
                if world.is_true(&world.get(&pt, "comment").await?).await? {
                    comment = world.get(&pt, "comment").await?;
                }
            }
            end_mark = world
                .get(
                    &world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "peek_token",
                            Args::default(),
                        )
                        .await?,
                    "end_mark",
                )
                .await?;
            event = call(
                world,
                "ruamel.yaml.parser:SequenceStartEvent",
                Args::new([
                    anchor.clone(),
                    tag.clone(),
                    implicit.clone(),
                    start_mark.clone(),
                    end_mark.clone(),
                ])
                .with("flow_style", Val::Bool(false))
                .with("comment", comment.clone()),
            )
            .await?;
            world
                .set(
                    &this,
                    "state",
                    world.get(&this, "parse_indentless_sequence_entry").await?,
                )
                .await?;
            return Ok(event.clone());
        }
        if world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "scanner").await?,
                        "check_token",
                        Args::new([world.look_up("ruamel.yaml.parser:ScalarToken").await?]),
                    )
                    .await?,
            )
            .await?
        {
            token = world
                .call(
                    &world.get(&this, "scanner").await?,
                    "get_token",
                    Args::default(),
                )
                .await?;
            end_mark = world.get(&token, "end_mark").await?;
            let mut dimplicit = Val::None;
            if (world.is_true(&world.get(&token, "plain").await?).await? && tag.is_none())
                || (equal(
                    world,
                    &call(world, "builtins:str", Args::new([tag.clone()])).await?,
                    &text("!"),
                )
                .await?)
            {
                dimplicit = Val::tuple([Val::Bool(true), Val::Bool(false)]);
            } else if tag.is_none() {
                dimplicit = Val::tuple([Val::Bool(false), Val::Bool(true)]);
            } else {
                dimplicit = Val::tuple([Val::Bool(false), Val::Bool(false)]);
            }
            event = call(
                world,
                "ruamel.yaml.parser:ScalarEvent",
                Args::new([
                    anchor.clone(),
                    tag.clone(),
                    dimplicit.clone(),
                    world.get(&token, "value").await?,
                    start_mark.clone(),
                    end_mark.clone(),
                ])
                .with("style", world.get(&token, "style").await?)
                .with("comment", world.get(&token, "comment").await?),
            )
            .await?;
            world
                .set(
                    &this,
                    "state",
                    world
                        .call(&world.get(&this, "states").await?, "pop", Args::default())
                        .await?,
                )
                .await?;
        } else if world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "scanner").await?,
                        "check_token",
                        Args::new([world
                            .look_up("ruamel.yaml.parser:FlowSequenceStartToken")
                            .await?]),
                    )
                    .await?,
            )
            .await?
        {
            pt = world
                .call(
                    &world.get(&this, "scanner").await?,
                    "peek_token",
                    Args::default(),
                )
                .await?;
            end_mark = world.get(&pt, "end_mark").await?;
            event = call(
                world,
                "ruamel.yaml.parser:SequenceStartEvent",
                Args::new([
                    anchor.clone(),
                    tag.clone(),
                    implicit.clone(),
                    start_mark.clone(),
                    end_mark.clone(),
                ])
                .with("flow_style", Val::Bool(true))
                .with("comment", world.get(&pt, "comment").await?),
            )
            .await?;
            world
                .set(
                    &this,
                    "state",
                    world.get(&this, "parse_flow_sequence_first_entry").await?,
                )
                .await?;
        } else if world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "scanner").await?,
                        "check_token",
                        Args::new([world
                            .look_up("ruamel.yaml.parser:FlowMappingStartToken")
                            .await?]),
                    )
                    .await?,
            )
            .await?
        {
            pt = world
                .call(
                    &world.get(&this, "scanner").await?,
                    "peek_token",
                    Args::default(),
                )
                .await?;
            end_mark = world.get(&pt, "end_mark").await?;
            event = call(
                world,
                "ruamel.yaml.parser:MappingStartEvent",
                Args::new([
                    anchor.clone(),
                    tag.clone(),
                    implicit.clone(),
                    start_mark.clone(),
                    end_mark.clone(),
                ])
                .with("flow_style", Val::Bool(true))
                .with("comment", world.get(&pt, "comment").await?),
            )
            .await?;
            world
                .set(
                    &this,
                    "state",
                    world.get(&this, "parse_flow_mapping_first_key").await?,
                )
                .await?;
        } else if world.is_true(&block_).await?
            && world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "check_token",
                            Args::new([world
                                .look_up("ruamel.yaml.parser:BlockSequenceStartToken")
                                .await?]),
                        )
                        .await?,
                )
                .await?
        {
            end_mark = world
                .get(
                    &world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "peek_token",
                            Args::default(),
                        )
                        .await?,
                    "start_mark",
                )
                .await?;
            pt = world
                .call(
                    &world.get(&this, "scanner").await?,
                    "peek_token",
                    Args::default(),
                )
                .await?;
            comment = world.get(&pt, "comment").await?;
            if comment.is_none() || (item(world, &comment, &Val::Int(1)).await?.is_none()) {
                comment = world
                    .call(&pt, "split_old_comment", Args::default())
                    .await?;
            }
            event = call(
                world,
                "ruamel.yaml.parser:SequenceStartEvent",
                Args::new([
                    anchor.clone(),
                    tag.clone(),
                    implicit.clone(),
                    start_mark.clone(),
                    end_mark.clone(),
                ])
                .with("flow_style", Val::Bool(false))
                .with("comment", comment.clone()),
            )
            .await?;
            world
                .set(
                    &this,
                    "state",
                    world.get(&this, "parse_block_sequence_first_entry").await?,
                )
                .await?;
        } else if world.is_true(&block_).await?
            && world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "check_token",
                            Args::new([world
                                .look_up("ruamel.yaml.parser:BlockMappingStartToken")
                                .await?]),
                        )
                        .await?,
                )
                .await?
        {
            end_mark = world
                .get(
                    &world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "peek_token",
                            Args::default(),
                        )
                        .await?,
                    "start_mark",
                )
                .await?;
            comment = world
                .get(
                    &world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "peek_token",
                            Args::default(),
                        )
                        .await?,
                    "comment",
                )
                .await?;
            event = call(
                world,
                "ruamel.yaml.parser:MappingStartEvent",
                Args::new([
                    anchor.clone(),
                    tag.clone(),
                    implicit.clone(),
                    start_mark.clone(),
                    end_mark.clone(),
                ])
                .with("flow_style", Val::Bool(false))
                .with("comment", comment.clone()),
            )
            .await?;
            world
                .set(
                    &this,
                    "state",
                    world.get(&this, "parse_block_mapping_first_key").await?,
                )
                .await?;
        } else if !anchor.is_none() || !tag.is_none() {
            event = call(
                world,
                "ruamel.yaml.parser:ScalarEvent",
                Args::new([
                    anchor.clone(),
                    tag.clone(),
                    Val::tuple([implicit.clone(), Val::Bool(false)]),
                    text(""),
                    start_mark.clone(),
                    end_mark.clone(),
                ]),
            )
            .await?;
            world
                .set(
                    &this,
                    "state",
                    world
                        .call(&world.get(&this, "states").await?, "pop", Args::default())
                        .await?,
                )
                .await?;
        } else {
            let mut node = Val::None;
            if world.is_true(&block_).await? {
                node = text("block");
            } else {
                node = text("flow");
            }
            token = world
                .call(
                    &world.get(&this, "scanner").await?,
                    "peek_token",
                    Args::default(),
                )
                .await?;
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.parser:ParserError",
                    Args::new([
                        {
                            let mut shown_10 = String::new();
                            shown_10.push_str("while parsing a ");
                            shown_10 += &shown(world, &node, 's', "").await?;
                            shown_10.push_str(" node");
                            Val::from(shown_10)
                        },
                        start_mark.clone(),
                        {
                            let mut shown_11 = String::new();
                            shown_11.push_str("expected the node content, but found ");
                            shown_11 +=
                                &shown(world, &world.get(&token, "id").await?, 'r', "").await?;
                            Val::from(shown_11)
                        },
                        world.get(&token, "start_mark").await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        Ok(event.clone())
    })
}

/// `ruamel.yaml.parser:Parser.parse_block_sequence_first_entry`
fn parser_parse_block_sequence_first_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let token = world
            .call(
                &world.get(&this, "scanner").await?,
                "get_token",
                Args::default(),
            )
            .await?;
        world
            .call(
                &world.get(&this, "marks").await?,
                "append",
                Args::new([world.get(&token, "start_mark").await?]),
            )
            .await?;
        world
            .call(&this, "parse_block_sequence_entry", Args::default())
            .await
    })
}

/// `ruamel.yaml.parser:Parser.parse_block_sequence_entry`
fn parser_parse_block_sequence_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut token = Val::None;
        if world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "scanner").await?,
                        "check_token",
                        Args::new([world.look_up("ruamel.yaml.parser:BlockEntryToken").await?]),
                    )
                    .await?,
            )
            .await?
        {
            token = world
                .call(
                    &world.get(&this, "scanner").await?,
                    "get_token",
                    Args::default(),
                )
                .await?;
            world
                .call(&this, "move_token_comment", Args::new([token.clone()]))
                .await?;
            if !(world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "check_token",
                            Args::new([
                                world.look_up("ruamel.yaml.parser:BlockEntryToken").await?,
                                world.look_up("ruamel.yaml.parser:BlockEndToken").await?,
                            ]),
                        )
                        .await?,
                )
                .await?)
            {
                world
                    .call(
                        &world.get(&this, "states").await?,
                        "append",
                        Args::new([world.get(&this, "parse_block_sequence_entry").await?]),
                    )
                    .await?;
                return world.call(&this, "parse_block_node", Args::default()).await;
            } else {
                world
                    .set(
                        &this,
                        "state",
                        world.get(&this, "parse_block_sequence_entry").await?,
                    )
                    .await?;
                return world
                    .call(
                        &this,
                        "process_empty_scalar",
                        Args::new([world.get(&token, "end_mark").await?]),
                    )
                    .await;
            }
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "scanner").await?,
                        "check_token",
                        Args::new([world.look_up("ruamel.yaml.parser:BlockEndToken").await?]),
                    )
                    .await?,
            )
            .await?)
        {
            token = world
                .call(
                    &world.get(&this, "scanner").await?,
                    "peek_token",
                    Args::default(),
                )
                .await?;
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.parser:ParserError",
                    Args::new([
                        text("while parsing a block collection"),
                        item(world, &world.get(&this, "marks").await?, &Val::Int(-1)).await?,
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("expected <block end>, but found ");
                            shown_1 +=
                                &shown(world, &world.get(&token, "id").await?, 'r', "").await?;
                            Val::from(shown_1)
                        },
                        world.get(&token, "start_mark").await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        token = world
            .call(
                &world.get(&this, "scanner").await?,
                "get_token",
                Args::default(),
            )
            .await?;
        let event = call(
            world,
            "ruamel.yaml.parser:SequenceEndEvent",
            Args::new([
                world.get(&token, "start_mark").await?,
                world.get(&token, "end_mark").await?,
            ])
            .with("comment", world.get(&token, "comment").await?),
        )
        .await?;
        world
            .set(
                &this,
                "state",
                world
                    .call(&world.get(&this, "states").await?, "pop", Args::default())
                    .await?,
            )
            .await?;
        world
            .call(&world.get(&this, "marks").await?, "pop", Args::default())
            .await?;
        Ok(event.clone())
    })
}

/// `ruamel.yaml.parser:Parser.parse_indentless_sequence_entry`
fn parser_parse_indentless_sequence_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut token = Val::None;
        if world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "scanner").await?,
                        "check_token",
                        Args::new([world.look_up("ruamel.yaml.parser:BlockEntryToken").await?]),
                    )
                    .await?,
            )
            .await?
        {
            token = world
                .call(
                    &world.get(&this, "scanner").await?,
                    "get_token",
                    Args::default(),
                )
                .await?;
            world
                .call(&this, "move_token_comment", Args::new([token.clone()]))
                .await?;
            if !(world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "check_token",
                            Args::new([
                                world.look_up("ruamel.yaml.parser:BlockEntryToken").await?,
                                world.look_up("ruamel.yaml.parser:KeyToken").await?,
                                world.look_up("ruamel.yaml.parser:ValueToken").await?,
                                world.look_up("ruamel.yaml.parser:BlockEndToken").await?,
                            ]),
                        )
                        .await?,
                )
                .await?)
            {
                world
                    .call(
                        &world.get(&this, "states").await?,
                        "append",
                        Args::new([world.get(&this, "parse_indentless_sequence_entry").await?]),
                    )
                    .await?;
                return world.call(&this, "parse_block_node", Args::default()).await;
            } else {
                world
                    .set(
                        &this,
                        "state",
                        world.get(&this, "parse_indentless_sequence_entry").await?,
                    )
                    .await?;
                return world
                    .call(
                        &this,
                        "process_empty_scalar",
                        Args::new([world.get(&token, "end_mark").await?]),
                    )
                    .await;
            }
        }
        token = world
            .call(
                &world.get(&this, "scanner").await?,
                "peek_token",
                Args::default(),
            )
            .await?;
        let mut c = Val::None;
        let mut start_mark = Val::None;
        if world.is_true(&world.get(&this, "loader").await?).await?
            && (world.get(&this, "loader.comment_handling").await?.is_none())
        {
            c = world.get(&token, "comment").await?;
            start_mark = world.get(&token, "start_mark").await?;
        } else {
            start_mark = world.get(&this, "last_event.end_mark").await?;
            c = world
                .call(
                    &this,
                    "distribute_comment",
                    Args::new([
                        world.get(&token, "comment").await?,
                        world.get(&start_mark, "line").await?,
                    ]),
                )
                .await?;
        }
        let event = call(
            world,
            "ruamel.yaml.parser:SequenceEndEvent",
            Args::new([start_mark.clone(), start_mark.clone()]).with("comment", c.clone()),
        )
        .await?;
        world
            .set(
                &this,
                "state",
                world
                    .call(&world.get(&this, "states").await?, "pop", Args::default())
                    .await?,
            )
            .await?;
        Ok(event.clone())
    })
}

/// `ruamel.yaml.parser:Parser.parse_block_mapping_first_key`
fn parser_parse_block_mapping_first_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let token = world
            .call(
                &world.get(&this, "scanner").await?,
                "get_token",
                Args::default(),
            )
            .await?;
        world
            .call(
                &world.get(&this, "marks").await?,
                "append",
                Args::new([world.get(&token, "start_mark").await?]),
            )
            .await?;
        world
            .call(&this, "parse_block_mapping_key", Args::default())
            .await
    })
}

/// `ruamel.yaml.parser:Parser.parse_block_mapping_key`
fn parser_parse_block_mapping_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut token = Val::None;
        if world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "scanner").await?,
                        "check_token",
                        Args::new([world.look_up("ruamel.yaml.parser:KeyToken").await?]),
                    )
                    .await?,
            )
            .await?
        {
            token = world
                .call(
                    &world.get(&this, "scanner").await?,
                    "get_token",
                    Args::default(),
                )
                .await?;
            world
                .call(&this, "move_token_comment", Args::new([token.clone()]))
                .await?;
            if !(world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "check_token",
                            Args::new([
                                world.look_up("ruamel.yaml.parser:KeyToken").await?,
                                world.look_up("ruamel.yaml.parser:ValueToken").await?,
                                world.look_up("ruamel.yaml.parser:BlockEndToken").await?,
                            ]),
                        )
                        .await?,
                )
                .await?)
            {
                world
                    .call(
                        &world.get(&this, "states").await?,
                        "append",
                        Args::new([world.get(&this, "parse_block_mapping_value").await?]),
                    )
                    .await?;
                return world
                    .call(
                        &this,
                        "parse_block_node_or_indentless_sequence",
                        Args::default(),
                    )
                    .await;
            } else {
                world
                    .set(
                        &this,
                        "state",
                        world.get(&this, "parse_block_mapping_value").await?,
                    )
                    .await?;
                return world
                    .call(
                        &this,
                        "process_empty_scalar",
                        Args::new([world.get(&token, "end_mark").await?]),
                    )
                    .await;
            }
        }
        if (ordered(
            world,
            &world.get(&this, "resolver.processing_version").await?,
            &Val::tuple([Val::Int(1), Val::Int(1)]),
            std::cmp::Ordering::is_gt,
        )
        .await?)
            && world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "check_token",
                            Args::new([world.look_up("ruamel.yaml.parser:ValueToken").await?]),
                        )
                        .await?,
                )
                .await?
        {
            world
                .set(
                    &this,
                    "state",
                    world.get(&this, "parse_block_mapping_value").await?,
                )
                .await?;
            return world
                .call(
                    &this,
                    "process_empty_scalar",
                    Args::new([world
                        .get(
                            &world
                                .call(
                                    &world.get(&this, "scanner").await?,
                                    "peek_token",
                                    Args::default(),
                                )
                                .await?,
                            "start_mark",
                        )
                        .await?]),
                )
                .await;
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "scanner").await?,
                        "check_token",
                        Args::new([world.look_up("ruamel.yaml.parser:BlockEndToken").await?]),
                    )
                    .await?,
            )
            .await?)
        {
            token = world
                .call(
                    &world.get(&this, "scanner").await?,
                    "peek_token",
                    Args::default(),
                )
                .await?;
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.parser:ParserError",
                    Args::new([
                        text("while parsing a block mapping"),
                        item(world, &world.get(&this, "marks").await?, &Val::Int(-1)).await?,
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("expected <block end>, but found ");
                            shown_1 +=
                                &shown(world, &world.get(&token, "id").await?, 'r', "").await?;
                            Val::from(shown_1)
                        },
                        world.get(&token, "start_mark").await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        token = world
            .call(
                &world.get(&this, "scanner").await?,
                "get_token",
                Args::default(),
            )
            .await?;
        world
            .call(&this, "move_token_comment", Args::new([token.clone()]))
            .await?;
        let event = call(
            world,
            "ruamel.yaml.parser:MappingEndEvent",
            Args::new([
                world.get(&token, "start_mark").await?,
                world.get(&token, "end_mark").await?,
            ])
            .with("comment", world.get(&token, "comment").await?),
        )
        .await?;
        world
            .set(
                &this,
                "state",
                world
                    .call(&world.get(&this, "states").await?, "pop", Args::default())
                    .await?,
            )
            .await?;
        world
            .call(&world.get(&this, "marks").await?, "pop", Args::default())
            .await?;
        Ok(event.clone())
    })
}

/// `ruamel.yaml.parser:Parser.parse_block_mapping_value`
fn parser_parse_block_mapping_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "scanner").await?,
                        "check_token",
                        Args::new([world.look_up("ruamel.yaml.parser:ValueToken").await?]),
                    )
                    .await?,
            )
            .await?
        {
            let mut token = world
                .call(
                    &world.get(&this, "scanner").await?,
                    "get_token",
                    Args::default(),
                )
                .await?;
            if world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "check_token",
                            Args::new([world.look_up("ruamel.yaml.parser:ValueToken").await?]),
                        )
                        .await?,
                )
                .await?
            {
                world
                    .call(&this, "move_token_comment", Args::new([token.clone()]))
                    .await?;
            } else if !(world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "check_token",
                            Args::new([world.look_up("ruamel.yaml.parser:KeyToken").await?]),
                        )
                        .await?,
                )
                .await?)
            {
                world
                    .call(
                        &this,
                        "move_token_comment",
                        Args::new([token.clone()]).with("empty", Val::Bool(true)),
                    )
                    .await?;
            }
            if !(world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "check_token",
                            Args::new([
                                world.look_up("ruamel.yaml.parser:KeyToken").await?,
                                world.look_up("ruamel.yaml.parser:ValueToken").await?,
                                world.look_up("ruamel.yaml.parser:BlockEndToken").await?,
                            ]),
                        )
                        .await?,
                )
                .await?)
            {
                world
                    .call(
                        &world.get(&this, "states").await?,
                        "append",
                        Args::new([world.get(&this, "parse_block_mapping_key").await?]),
                    )
                    .await?;
                return world
                    .call(
                        &this,
                        "parse_block_node_or_indentless_sequence",
                        Args::default(),
                    )
                    .await;
            } else {
                world
                    .set(
                        &this,
                        "state",
                        world.get(&this, "parse_block_mapping_key").await?,
                    )
                    .await?;
                let mut comment = world.get(&token, "comment").await?;
                if comment.is_none() {
                    token = world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "peek_token",
                            Args::default(),
                        )
                        .await?;
                    comment = world.get(&token, "comment").await?;
                    if world.is_true(&comment).await? {
                        world
                            .set(
                                &token,
                                "_comment",
                                list(vec![Val::None, item(world, &comment, &Val::Int(1)).await?]),
                            )
                            .await?;
                        comment = list(vec![item(world, &comment, &Val::Int(0)).await?, Val::None]);
                    }
                }
                return world
                    .call(
                        &this,
                        "process_empty_scalar",
                        Args::new([world.get(&token, "end_mark").await?])
                            .with("comment", comment.clone()),
                    )
                    .await;
            }
        } else {
            world
                .set(
                    &this,
                    "state",
                    world.get(&this, "parse_block_mapping_key").await?,
                )
                .await?;
            let token = world
                .call(
                    &world.get(&this, "scanner").await?,
                    "peek_token",
                    Args::default(),
                )
                .await?;
            return world
                .call(
                    &this,
                    "process_empty_scalar",
                    Args::new([world.get(&token, "start_mark").await?]),
                )
                .await;
        }
    })
}

/// `ruamel.yaml.parser:Parser.parse_flow_sequence_first_entry`
fn parser_parse_flow_sequence_first_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let token = world
            .call(
                &world.get(&this, "scanner").await?,
                "get_token",
                Args::default(),
            )
            .await?;
        world
            .call(
                &world.get(&this, "marks").await?,
                "append",
                Args::new([world.get(&token, "start_mark").await?]),
            )
            .await?;
        world
            .call(
                &this,
                "parse_flow_sequence_entry",
                Args::default().with("first", Val::Bool(true)),
            )
            .await
    })
}

/// `ruamel.yaml.parser:Parser.parse_flow_sequence_entry`
fn parser_parse_flow_sequence_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let first = locals.take("first");
        let mut token = Val::None;
        let mut event = Val::None;
        if !(world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "scanner").await?,
                        "check_token",
                        Args::new([world
                            .look_up("ruamel.yaml.parser:FlowSequenceEndToken")
                            .await?]),
                    )
                    .await?,
            )
            .await?)
        {
            if !world.is_true(&first).await? {
                if world
                    .is_true(
                        &world
                            .call(
                                &world.get(&this, "scanner").await?,
                                "check_token",
                                Args::new([world
                                    .look_up("ruamel.yaml.parser:FlowEntryToken")
                                    .await?]),
                            )
                            .await?,
                    )
                    .await?
                {
                    world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "get_token",
                            Args::default(),
                        )
                        .await?;
                } else {
                    token = world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "peek_token",
                            Args::default(),
                        )
                        .await?;
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "ruamel.yaml.parser:ParserError",
                            Args::new([
                                text("while parsing a flow sequence"),
                                item(world, &world.get(&this, "marks").await?, &Val::Int(-1))
                                    .await?,
                                {
                                    let mut shown_1 = String::new();
                                    shown_1.push_str("expected ',' or ']', but got ");
                                    shown_1 +=
                                        &shown(world, &world.get(&token, "id").await?, 'r', "")
                                            .await?;
                                    Val::from(shown_1)
                                },
                                world.get(&token, "start_mark").await?,
                            ]),
                        )
                        .await?,
                    )
                    .await);
                }
            }
            if world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "check_token",
                            Args::new([world.look_up("ruamel.yaml.parser:KeyToken").await?]),
                        )
                        .await?,
                )
                .await?
            {
                token = world
                    .call(
                        &world.get(&this, "scanner").await?,
                        "peek_token",
                        Args::default(),
                    )
                    .await?;
                event = call(
                    world,
                    "ruamel.yaml.parser:MappingStartEvent",
                    Args::new([
                        Val::None,
                        Val::None,
                        Val::Bool(true),
                        world.get(&token, "start_mark").await?,
                        world.get(&token, "end_mark").await?,
                    ])
                    .with("flow_style", Val::Bool(true)),
                )
                .await?;
                world
                    .set(
                        &this,
                        "state",
                        world
                            .get(&this, "parse_flow_sequence_entry_mapping_key")
                            .await?,
                    )
                    .await?;
                return Ok(event.clone());
            } else if !(world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "check_token",
                            Args::new([world
                                .look_up("ruamel.yaml.parser:FlowSequenceEndToken")
                                .await?]),
                        )
                        .await?,
                )
                .await?)
            {
                world
                    .call(
                        &world.get(&this, "states").await?,
                        "append",
                        Args::new([world.get(&this, "parse_flow_sequence_entry").await?]),
                    )
                    .await?;
                return world.call(&this, "parse_flow_node", Args::default()).await;
            }
        }
        token = world
            .call(
                &world.get(&this, "scanner").await?,
                "get_token",
                Args::default(),
            )
            .await?;
        event = call(
            world,
            "ruamel.yaml.parser:SequenceEndEvent",
            Args::new([
                world.get(&token, "start_mark").await?,
                world.get(&token, "end_mark").await?,
            ])
            .with("comment", world.get(&token, "comment").await?),
        )
        .await?;
        world
            .set(
                &this,
                "state",
                world
                    .call(&world.get(&this, "states").await?, "pop", Args::default())
                    .await?,
            )
            .await?;
        world
            .call(&world.get(&this, "marks").await?, "pop", Args::default())
            .await?;
        Ok(event.clone())
    })
}

/// `ruamel.yaml.parser:Parser.parse_flow_sequence_entry_mapping_key`
fn parser_parse_flow_sequence_entry_mapping_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let token = world
            .call(
                &world.get(&this, "scanner").await?,
                "get_token",
                Args::default(),
            )
            .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "scanner").await?,
                        "check_token",
                        Args::new([
                            world.look_up("ruamel.yaml.parser:ValueToken").await?,
                            world.look_up("ruamel.yaml.parser:FlowEntryToken").await?,
                            world
                                .look_up("ruamel.yaml.parser:FlowSequenceEndToken")
                                .await?,
                        ]),
                    )
                    .await?,
            )
            .await?)
        {
            world
                .call(
                    &world.get(&this, "states").await?,
                    "append",
                    Args::new([world
                        .get(&this, "parse_flow_sequence_entry_mapping_value")
                        .await?]),
                )
                .await?;
            return world.call(&this, "parse_flow_node", Args::default()).await;
        } else {
            world
                .set(
                    &this,
                    "state",
                    world
                        .get(&this, "parse_flow_sequence_entry_mapping_value")
                        .await?,
                )
                .await?;
            return world
                .call(
                    &this,
                    "process_empty_scalar",
                    Args::new([world.get(&token, "end_mark").await?]),
                )
                .await;
        }
    })
}

/// `ruamel.yaml.parser:Parser.parse_flow_sequence_entry_mapping_value`
fn parser_parse_flow_sequence_entry_mapping_value(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "scanner").await?,
                        "check_token",
                        Args::new([world.look_up("ruamel.yaml.parser:ValueToken").await?]),
                    )
                    .await?,
            )
            .await?
        {
            let token = world
                .call(
                    &world.get(&this, "scanner").await?,
                    "get_token",
                    Args::default(),
                )
                .await?;
            if !(world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "check_token",
                            Args::new([
                                world.look_up("ruamel.yaml.parser:FlowEntryToken").await?,
                                world
                                    .look_up("ruamel.yaml.parser:FlowSequenceEndToken")
                                    .await?,
                            ]),
                        )
                        .await?,
                )
                .await?)
            {
                world
                    .call(
                        &world.get(&this, "states").await?,
                        "append",
                        Args::new([world
                            .get(&this, "parse_flow_sequence_entry_mapping_end")
                            .await?]),
                    )
                    .await?;
                return world.call(&this, "parse_flow_node", Args::default()).await;
            } else {
                world
                    .set(
                        &this,
                        "state",
                        world
                            .get(&this, "parse_flow_sequence_entry_mapping_end")
                            .await?,
                    )
                    .await?;
                return world
                    .call(
                        &this,
                        "process_empty_scalar",
                        Args::new([world.get(&token, "end_mark").await?]),
                    )
                    .await;
            }
        } else {
            world
                .set(
                    &this,
                    "state",
                    world
                        .get(&this, "parse_flow_sequence_entry_mapping_end")
                        .await?,
                )
                .await?;
            let token = world
                .call(
                    &world.get(&this, "scanner").await?,
                    "peek_token",
                    Args::default(),
                )
                .await?;
            return world
                .call(
                    &this,
                    "process_empty_scalar",
                    Args::new([world.get(&token, "start_mark").await?]),
                )
                .await;
        }
    })
}

/// `ruamel.yaml.parser:Parser.parse_flow_sequence_entry_mapping_end`
fn parser_parse_flow_sequence_entry_mapping_end(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .set(
                &this,
                "state",
                world.get(&this, "parse_flow_sequence_entry").await?,
            )
            .await?;
        let token = world
            .call(
                &world.get(&this, "scanner").await?,
                "peek_token",
                Args::default(),
            )
            .await?;
        call(
            world,
            "ruamel.yaml.parser:MappingEndEvent",
            Args::new([
                world.get(&token, "start_mark").await?,
                world.get(&token, "start_mark").await?,
            ]),
        )
        .await
    })
}

/// `ruamel.yaml.parser:Parser.parse_flow_mapping_first_key`
fn parser_parse_flow_mapping_first_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let token = world
            .call(
                &world.get(&this, "scanner").await?,
                "get_token",
                Args::default(),
            )
            .await?;
        world
            .call(
                &world.get(&this, "marks").await?,
                "append",
                Args::new([world.get(&token, "start_mark").await?]),
            )
            .await?;
        world
            .call(
                &this,
                "parse_flow_mapping_key",
                Args::default().with("first", Val::Bool(true)),
            )
            .await
    })
}

/// `ruamel.yaml.parser:Parser.parse_flow_mapping_key`
fn parser_parse_flow_mapping_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let first = locals.take("first");
        let mut token = Val::None;
        if !(world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "scanner").await?,
                        "check_token",
                        Args::new([world
                            .look_up("ruamel.yaml.parser:FlowMappingEndToken")
                            .await?]),
                    )
                    .await?,
            )
            .await?)
        {
            if !world.is_true(&first).await? {
                if world
                    .is_true(
                        &world
                            .call(
                                &world.get(&this, "scanner").await?,
                                "check_token",
                                Args::new([world
                                    .look_up("ruamel.yaml.parser:FlowEntryToken")
                                    .await?]),
                            )
                            .await?,
                    )
                    .await?
                {
                    world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "get_token",
                            Args::default(),
                        )
                        .await?;
                } else {
                    token = world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "peek_token",
                            Args::default(),
                        )
                        .await?;
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "ruamel.yaml.parser:ParserError",
                            Args::new([
                                text("while parsing a flow mapping"),
                                item(world, &world.get(&this, "marks").await?, &Val::Int(-1))
                                    .await?,
                                {
                                    let mut shown_1 = String::new();
                                    shown_1.push_str("expected ',' or '}', but got ");
                                    shown_1 +=
                                        &shown(world, &world.get(&token, "id").await?, 'r', "")
                                            .await?;
                                    Val::from(shown_1)
                                },
                                world.get(&token, "start_mark").await?,
                            ]),
                        )
                        .await?,
                    )
                    .await);
                }
            }
            if world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "check_token",
                            Args::new([world.look_up("ruamel.yaml.parser:KeyToken").await?]),
                        )
                        .await?,
                )
                .await?
            {
                token = world
                    .call(
                        &world.get(&this, "scanner").await?,
                        "get_token",
                        Args::default(),
                    )
                    .await?;
                if !(world
                    .is_true(
                        &world
                            .call(
                                &world.get(&this, "scanner").await?,
                                "check_token",
                                Args::new([
                                    world.look_up("ruamel.yaml.parser:ValueToken").await?,
                                    world.look_up("ruamel.yaml.parser:FlowEntryToken").await?,
                                    world
                                        .look_up("ruamel.yaml.parser:FlowMappingEndToken")
                                        .await?,
                                ]),
                            )
                            .await?,
                    )
                    .await?)
                {
                    world
                        .call(
                            &world.get(&this, "states").await?,
                            "append",
                            Args::new([world.get(&this, "parse_flow_mapping_value").await?]),
                        )
                        .await?;
                    return world.call(&this, "parse_flow_node", Args::default()).await;
                } else {
                    world
                        .set(
                            &this,
                            "state",
                            world.get(&this, "parse_flow_mapping_value").await?,
                        )
                        .await?;
                    return world
                        .call(
                            &this,
                            "process_empty_scalar",
                            Args::new([world.get(&token, "end_mark").await?]),
                        )
                        .await;
                }
            } else if (ordered(
                world,
                &world.get(&this, "resolver.processing_version").await?,
                &Val::tuple([Val::Int(1), Val::Int(1)]),
                std::cmp::Ordering::is_gt,
            )
            .await?)
                && world
                    .is_true(
                        &world
                            .call(
                                &world.get(&this, "scanner").await?,
                                "check_token",
                                Args::new([world.look_up("ruamel.yaml.parser:ValueToken").await?]),
                            )
                            .await?,
                    )
                    .await?
            {
                world
                    .set(
                        &this,
                        "state",
                        world.get(&this, "parse_flow_mapping_value").await?,
                    )
                    .await?;
                return world
                    .call(
                        &this,
                        "process_empty_scalar",
                        Args::new([world
                            .get(
                                &world
                                    .call(
                                        &world.get(&this, "scanner").await?,
                                        "peek_token",
                                        Args::default(),
                                    )
                                    .await?,
                                "end_mark",
                            )
                            .await?]),
                    )
                    .await;
            } else if !(world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "check_token",
                            Args::new([world
                                .look_up("ruamel.yaml.parser:FlowMappingEndToken")
                                .await?]),
                        )
                        .await?,
                )
                .await?)
            {
                world
                    .call(
                        &world.get(&this, "states").await?,
                        "append",
                        Args::new([world.get(&this, "parse_flow_mapping_empty_value").await?]),
                    )
                    .await?;
                return world.call(&this, "parse_flow_node", Args::default()).await;
            }
        }
        token = world
            .call(
                &world.get(&this, "scanner").await?,
                "get_token",
                Args::default(),
            )
            .await?;
        let event = call(
            world,
            "ruamel.yaml.parser:MappingEndEvent",
            Args::new([
                world.get(&token, "start_mark").await?,
                world.get(&token, "end_mark").await?,
            ])
            .with("comment", world.get(&token, "comment").await?),
        )
        .await?;
        world
            .set(
                &this,
                "state",
                world
                    .call(&world.get(&this, "states").await?, "pop", Args::default())
                    .await?,
            )
            .await?;
        world
            .call(&world.get(&this, "marks").await?, "pop", Args::default())
            .await?;
        Ok(event.clone())
    })
}

/// `ruamel.yaml.parser:Parser.parse_flow_mapping_value`
fn parser_parse_flow_mapping_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "scanner").await?,
                        "check_token",
                        Args::new([world.look_up("ruamel.yaml.parser:ValueToken").await?]),
                    )
                    .await?,
            )
            .await?
        {
            let token = world
                .call(
                    &world.get(&this, "scanner").await?,
                    "get_token",
                    Args::default(),
                )
                .await?;
            if !(world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "check_token",
                            Args::new([
                                world.look_up("ruamel.yaml.parser:FlowEntryToken").await?,
                                world
                                    .look_up("ruamel.yaml.parser:FlowMappingEndToken")
                                    .await?,
                            ]),
                        )
                        .await?,
                )
                .await?)
            {
                world
                    .call(
                        &world.get(&this, "states").await?,
                        "append",
                        Args::new([world.get(&this, "parse_flow_mapping_key").await?]),
                    )
                    .await?;
                return world.call(&this, "parse_flow_node", Args::default()).await;
            } else {
                world
                    .set(
                        &this,
                        "state",
                        world.get(&this, "parse_flow_mapping_key").await?,
                    )
                    .await?;
                return world
                    .call(
                        &this,
                        "process_empty_scalar",
                        Args::new([world.get(&token, "end_mark").await?]),
                    )
                    .await;
            }
        } else {
            world
                .set(
                    &this,
                    "state",
                    world.get(&this, "parse_flow_mapping_key").await?,
                )
                .await?;
            let token = world
                .call(
                    &world.get(&this, "scanner").await?,
                    "peek_token",
                    Args::default(),
                )
                .await?;
            return world
                .call(
                    &this,
                    "process_empty_scalar",
                    Args::new([world.get(&token, "start_mark").await?]),
                )
                .await;
        }
    })
}

/// `ruamel.yaml.parser:Parser.parse_flow_mapping_empty_value`
fn parser_parse_flow_mapping_empty_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .set(
                &this,
                "state",
                world.get(&this, "parse_flow_mapping_key").await?,
            )
            .await?;
        world
            .call(
                &this,
                "process_empty_scalar",
                Args::new([world
                    .get(
                        &world
                            .call(
                                &world.get(&this, "scanner").await?,
                                "peek_token",
                                Args::default(),
                            )
                            .await?,
                        "start_mark",
                    )
                    .await?]),
            )
            .await
    })
}

/// `ruamel.yaml.parser:Parser.process_empty_scalar`
fn parser_process_empty_scalar(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mark = locals.take("mark");
        let comment = locals.take("comment");
        call(
            world,
            "ruamel.yaml.parser:ScalarEvent",
            Args::new([
                Val::None,
                Val::None,
                Val::tuple([Val::Bool(true), Val::Bool(false)]),
                text(""),
                mark.clone(),
                mark.clone(),
            ])
            .with("comment", comment.clone()),
        )
        .await
    })
}

/// `ruamel.yaml.parser:Parser.move_token_comment`
fn parser_move_token_comment(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `ruamel.yaml.parser:RoundTripParser.select_tag_transform`
fn round_trip_parser_select_tag_transform(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tag = locals.take("tag");
        if tag.is_none() {
            return Ok(Val::None);
        }
        world
            .call(&tag, "select_transform", Args::new([Val::Bool(true)]))
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.parser:RoundTripParser.move_token_comment`
fn round_trip_parser_move_token_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let token = locals.take("token");
        let nt = locals.take("nt");
        let empty = locals.take("empty");
        world
            .call(
                &token,
                "move_old_comment",
                Args::new([if nt.is_none() {
                    world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "peek_token",
                            Args::default(),
                        )
                        .await?
                } else {
                    nt.clone()
                }])
                .with("empty", empty.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.parser:RoundTripParserSC.move_token_comment`
fn round_trip_parser_sc_move_token_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let token = locals.take("token");
        let nt = locals.take("nt");
        let empty = locals.take("empty");
        world
            .call(
                &token,
                "move_new_comment",
                Args::new([if nt.is_none() {
                    world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "peek_token",
                            Args::default(),
                        )
                        .await?
                } else {
                    nt.clone()
                }])
                .with("empty", empty.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.parser:RoundTripParserSC.distribute_comment`
fn round_trip_parser_sc_distribute_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let comment = locals.take("comment");
        let line = locals.take("line");
        if comment.is_none() {
            return Ok(Val::None);
        }
        if !(world
            .is_true(&item(world, &comment, &Val::Int(0)).await?)
            .await?)
        {
            return Ok(Val::None);
        }
        if !(equal(
            world,
            &item(
                world,
                &item(world, &comment, &Val::Int(0)).await?,
                &Val::Int(0),
            )
            .await?,
            &op(world, Op::Add, &line, &Val::Int(1)).await?,
        )
        .await?)
        {
            return Err(raised(
                world,
                &call(world, "builtins:AssertionError", Args::default()).await?,
            )
            .await);
        }
        let typ = op(
            world,
            Op::And,
            &world.get(&this, "loader.comment_handling").await?,
            &Val::Int(3),
        )
        .await?;
        if equal(
            world,
            &typ,
            &world.look_up("ruamel.yaml.parser:C_POST").await?,
        )
        .await?
        {
            return Ok(Val::None);
        }
        let mut c = Val::None;
        if equal(
            world,
            &typ,
            &world.look_up("ruamel.yaml.parser:C_PRE").await?,
        )
        .await?
        {
            c = list(vec![
                Val::None,
                Val::None,
                item(world, &comment, &Val::Int(0)).await?,
            ]);
            put_item(world, &comment, &Val::Int(0), Val::None).await?;
            return Ok(c.clone());
        }
        let mut idx = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:enumerate",
                Args::new([item(world, &comment, &Val::Int(0)).await?]),
            )
            .await?,
        )
        .await?;
        let is_ended_6 = 'whole_5: {
            while let Some(thing_2) = each_1.next(world).await? {
                let [part_3, part_4] = unpack(world, &thing_2).await?;
                idx = part_3;
                let cmntidx = part_4;
                if world
                    .is_instance(
                        &item(
                            world,
                            &world.get(&this, "scanner.comments").await?,
                            &cmntidx,
                        )
                        .await?,
                        &world.look_up("ruamel.yaml.parser:BlankLineComment").await?,
                    )
                    .await?
                {
                    break 'whole_5 false;
                }
            }
            true
        };
        if is_ended_6 {
            return Ok(Val::None);
        }
        if equal(world, &idx, &Val::Int(0)).await? {
            return Ok(Val::None);
        }
        if equal(
            world,
            &typ,
            &world
                .look_up("ruamel.yaml.parser:C_SPLIT_ON_FIRST_BLANK")
                .await?,
        )
        .await?
        {
            c = list(vec![
                Val::None,
                Val::None,
                item(
                    world,
                    &item(world, &comment, &Val::Int(0)).await?,
                    &slice(world, Val::None, idx.clone(), Val::None).await?,
                )
                .await?,
            ]);
            put_item(
                world,
                &comment,
                &Val::Int(0),
                item(
                    world,
                    &item(world, &comment, &Val::Int(0)).await?,
                    &slice(world, idx.clone(), Val::None, Val::None).await?,
                )
                .await?,
            )
            .await?;
            return Ok(c.clone());
        }
        return Err(raised(world, &world.name("builtins:NotImplementedError")?).await);
    })
}

pub(super) static NAMES: Names = &[
    code!("ruamel.yaml.parser:xprintf", xprintf),
    code!("ruamel.yaml.parser:Parser.__init__", parser_init),
    code!(
        "ruamel.yaml.parser:Parser.reset_parser",
        parser_reset_parser
    ),
    code!("ruamel.yaml.parser:Parser.dispose", parser_dispose),
    code!("ruamel.yaml.parser:Parser.scanner", parser_scanner),
    code!("ruamel.yaml.parser:Parser.resolver", parser_resolver),
    code!("ruamel.yaml.parser:Parser.check_event", parser_check_event),
    code!("ruamel.yaml.parser:Parser.peek_event", parser_peek_event),
    code!("ruamel.yaml.parser:Parser.get_event", parser_get_event),
    code!(
        "ruamel.yaml.parser:Parser.parse_stream_start",
        parser_parse_stream_start
    ),
    code!(
        "ruamel.yaml.parser:Parser.parse_implicit_document_start",
        parser_parse_implicit_document_start
    ),
    code!(
        "ruamel.yaml.parser:Parser.parse_document_start",
        parser_parse_document_start
    ),
    code!(
        "ruamel.yaml.parser:Parser.parse_document_end",
        parser_parse_document_end
    ),
    code!(
        "ruamel.yaml.parser:Parser.parse_document_content",
        parser_parse_document_content
    ),
    code!(
        "ruamel.yaml.parser:Parser.process_directives",
        parser_process_directives
    ),
    code!(
        "ruamel.yaml.parser:Parser.parse_block_node",
        parser_parse_block_node
    ),
    code!(
        "ruamel.yaml.parser:Parser.parse_flow_node",
        parser_parse_flow_node
    ),
    code!(
        "ruamel.yaml.parser:Parser.parse_block_node_or_indentless_sequence",
        parser_parse_block_node_or_indentless_sequence
    ),
    code!(
        "ruamel.yaml.parser:Parser.select_tag_transform",
        parser_select_tag_transform
    ),
    code!("ruamel.yaml.parser:Parser.parse_node", parser_parse_node),
    code!(
        "ruamel.yaml.parser:Parser.parse_block_sequence_first_entry",
        parser_parse_block_sequence_first_entry
    ),
    code!(
        "ruamel.yaml.parser:Parser.parse_block_sequence_entry",
        parser_parse_block_sequence_entry
    ),
    code!(
        "ruamel.yaml.parser:Parser.parse_indentless_sequence_entry",
        parser_parse_indentless_sequence_entry
    ),
    code!(
        "ruamel.yaml.parser:Parser.parse_block_mapping_first_key",
        parser_parse_block_mapping_first_key
    ),
    code!(
        "ruamel.yaml.parser:Parser.parse_block_mapping_key",
        parser_parse_block_mapping_key
    ),
    code!(
        "ruamel.yaml.parser:Parser.parse_block_mapping_value",
        parser_parse_block_mapping_value
    ),
    code!(
        "ruamel.yaml.parser:Parser.parse_flow_sequence_first_entry",
        parser_parse_flow_sequence_first_entry
    ),
    code!(
        "ruamel.yaml.parser:Parser.parse_flow_sequence_entry",
        parser_parse_flow_sequence_entry
    ),
    code!(
        "ruamel.yaml.parser:Parser.parse_flow_sequence_entry_mapping_key",
        parser_parse_flow_sequence_entry_mapping_key
    ),
    code!(
        "ruamel.yaml.parser:Parser.parse_flow_sequence_entry_mapping_value",
        parser_parse_flow_sequence_entry_mapping_value
    ),
    code!(
        "ruamel.yaml.parser:Parser.parse_flow_sequence_entry_mapping_end",
        parser_parse_flow_sequence_entry_mapping_end
    ),
    code!(
        "ruamel.yaml.parser:Parser.parse_flow_mapping_first_key",
        parser_parse_flow_mapping_first_key
    ),
    code!(
        "ruamel.yaml.parser:Parser.parse_flow_mapping_key",
        parser_parse_flow_mapping_key
    ),
    code!(
        "ruamel.yaml.parser:Parser.parse_flow_mapping_value",
        parser_parse_flow_mapping_value
    ),
    code!(
        "ruamel.yaml.parser:Parser.parse_flow_mapping_empty_value",
        parser_parse_flow_mapping_empty_value
    ),
    code!(
        "ruamel.yaml.parser:Parser.process_empty_scalar",
        parser_process_empty_scalar
    ),
    code!(
        "ruamel.yaml.parser:Parser.move_token_comment",
        parser_move_token_comment
    ),
    code!(
        "ruamel.yaml.parser:RoundTripParser.select_tag_transform",
        round_trip_parser_select_tag_transform
    ),
    code!(
        "ruamel.yaml.parser:RoundTripParser.move_token_comment",
        round_trip_parser_move_token_comment
    ),
    code!(
        "ruamel.yaml.parser:RoundTripParserSC.move_token_comment",
        round_trip_parser_sc_move_token_comment
    ),
    code!(
        "ruamel.yaml.parser:RoundTripParserSC.distribute_comment",
        round_trip_parser_sc_distribute_comment
    ),
];
