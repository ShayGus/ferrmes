//! `email.feedparser` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `email.feedparser:BufferedSubFile.__init__`
fn buffered_sub_file_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .set(
                &this,
                "_partial",
                call(
                    world,
                    "email.feedparser:StringIO",
                    Args::default().with("newline", text("")),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &this,
                "_lines",
                call(world, "email.feedparser:deque", Args::default()).await?,
            )
            .await?;
        world.set(&this, "_eofstack", list(vec![])).await?;
        world.set(&this, "_closed", Val::Bool(false)).await?;
        Ok(Val::None)
    })
}

/// `email.feedparser:BufferedSubFile.push_eof_matcher`
fn buffered_sub_file_push_eof_matcher(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let pred = locals.take("pred");
        world
            .call(
                &world.get(&this, "_eofstack").await?,
                "append",
                Args::new([pred.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `email.feedparser:BufferedSubFile.pop_eof_matcher`
fn buffered_sub_file_pop_eof_matcher(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.get(&this, "_eofstack").await?,
                "pop",
                Args::default(),
            )
            .await
    })
}

/// `email.feedparser:BufferedSubFile.close`
fn buffered_sub_file_close(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.get(&this, "_partial").await?,
                "seek",
                Args::new([Val::Int(0)]),
            )
            .await?;
        world
            .call(
                &this,
                "pushlines",
                Args::new([world
                    .call(
                        &world.get(&this, "_partial").await?,
                        "readlines",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
        world
            .call(
                &world.get(&this, "_partial").await?,
                "seek",
                Args::new([Val::Int(0)]),
            )
            .await?;
        world
            .call(
                &world.get(&this, "_partial").await?,
                "truncate",
                Args::default(),
            )
            .await?;
        world.set(&this, "_closed", Val::Bool(true)).await?;
        Ok(Val::None)
    })
}

/// `email.feedparser:BufferedSubFile.readline`
fn buffered_sub_file_readline(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world.is_true(&world.get(&this, "_lines").await?).await?) {
            if world.is_true(&world.get(&this, "_closed").await?).await? {
                return Ok(text(""));
            }
            return world.look_up("email.feedparser:NeedMoreData").await;
        }
        let line = world
            .call(
                &world.get(&this, "_lines").await?,
                "popleft",
                Args::default(),
            )
            .await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:reversed",
                Args::new([world.get(&this, "_eofstack").await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let ateof = thing_2;
            if world
                .is_true(
                    &world
                        .call(&ateof, "__call__", Args::new([line.clone()]))
                        .await?,
                )
                .await?
            {
                world
                    .call(
                        &world.get(&this, "_lines").await?,
                        "appendleft",
                        Args::new([line.clone()]),
                    )
                    .await?;
                return Ok(text(""));
            }
        }
        Ok(line.clone())
    })
}

/// `email.feedparser:BufferedSubFile.unreadline`
fn buffered_sub_file_unreadline(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let line = locals.take("line");
        if !(!is_same(
            &line,
            &world.look_up("email.feedparser:NeedMoreData").await?,
        )) {
            return Err(raised(
                world,
                &call(world, "builtins:AssertionError", Args::default()).await?,
            )
            .await);
        }
        world
            .call(
                &world.get(&this, "_lines").await?,
                "appendleft",
                Args::new([line.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `email.feedparser:BufferedSubFile.push`
fn buffered_sub_file_push(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        world
            .call(
                &world.get(&this, "_partial").await?,
                "write",
                Args::new([data.clone()]),
            )
            .await?;
        if (!contains(world, &data, &text("\n")).await?)
            && (!contains(world, &data, &text("\r")).await?)
        {
            return Ok(Val::None);
        }
        world
            .call(
                &world.get(&this, "_partial").await?,
                "seek",
                Args::new([Val::Int(0)]),
            )
            .await?;
        let parts = world
            .call(
                &world.get(&this, "_partial").await?,
                "readlines",
                Args::default(),
            )
            .await?;
        world
            .call(
                &world.get(&this, "_partial").await?,
                "seek",
                Args::new([Val::Int(0)]),
            )
            .await?;
        world
            .call(
                &world.get(&this, "_partial").await?,
                "truncate",
                Args::default(),
            )
            .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &item(world, &parts, &Val::Int(-1)).await?,
                        "endswith",
                        Args::new([text("\n")]),
                    )
                    .await?,
            )
            .await?)
        {
            world
                .call(
                    &world.get(&this, "_partial").await?,
                    "write",
                    Args::new([world.call(&parts, "pop", Args::default()).await?]),
                )
                .await?;
        }
        world
            .call(&this, "pushlines", Args::new([parts.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `email.feedparser:BufferedSubFile.pushlines`
fn buffered_sub_file_pushlines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let lines = locals.take("lines");
        world
            .call(
                &world.get(&this, "_lines").await?,
                "extend",
                Args::new([lines.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `email.feedparser:BufferedSubFile.__iter__`
fn buffered_sub_file_iter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let this = locals.take("self");
        Ok(this.clone())
    })
}

/// `email.feedparser:BufferedSubFile.__next__`
fn buffered_sub_file_next(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let line = world.call(&this, "readline", Args::default()).await?;
        if equal(world, &line, &text("")).await? {
            return Err(raised(world, &world.name("builtins:StopIteration")?).await);
        }
        Ok(line.clone())
    })
}

/// `email.feedparser:FeedParser.__init__`
fn feed_parser_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let factory = locals.take("_factory");
        let policy = locals.take("policy");
        world.set(&this, "policy", policy.clone()).await?;
        world
            .set(&this, "_old_style_factory", Val::Bool(false))
            .await?;
        if factory.is_none() {
            if world.get(&policy, "message_factory").await?.is_none() {
                let message = world.look_up("email.message:Message").await?;
                world.set(&this, "_factory", message.clone()).await?;
            } else {
                world
                    .set(
                        &this,
                        "_factory",
                        world.get(&policy, "message_factory").await?,
                    )
                    .await?;
            }
        } else {
            world.set(&this, "_factory", factory.clone()).await?;
            let mut done_1 = block(async {
                world
                    .call(
                        &factory,
                        "__call__",
                        Args::default().with("policy", world.get(&this, "policy").await?),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:TypeError")?).await? {
                    done_1 = block(async {
                        world
                            .set(&this, "_old_style_factory", Val::Bool(true))
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_1?;
        }
        world
            .set(
                &this,
                "_input",
                call(world, "email.feedparser:BufferedSubFile", Args::default()).await?,
            )
            .await?;
        world.set(&this, "_msgstack", list(vec![])).await?;
        world
            .set(
                &this,
                "_parse",
                world
                    .get(
                        &world.call(&this, "_parsegen", Args::default()).await?,
                        "__next__",
                    )
                    .await?,
            )
            .await?;
        world.set(&this, "_cur", Val::None).await?;
        world.set(&this, "_last", Val::None).await?;
        world.set(&this, "_headersonly", Val::Bool(false)).await?;
        Ok(Val::None)
    })
}

/// `email.feedparser:FeedParser._set_headersonly`
fn feed_parser_set_headersonly(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.set(&this, "_headersonly", Val::Bool(true)).await?;
        Ok(Val::None)
    })
}

/// `email.feedparser:FeedParser.feed`
fn feed_parser_feed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        world
            .call(
                &world.get(&this, "_input").await?,
                "push",
                Args::new([data.clone()]),
            )
            .await?;
        world.call(&this, "_call_parse", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `email.feedparser:FeedParser._call_parse`
fn feed_parser_call_parse(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut done_1 = block(async {
            world.call(&this, "_parse", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:StopIteration")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

/// `email.feedparser:FeedParser.close`
fn feed_parser_close(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&world.get(&this, "_input").await?, "close", Args::default())
            .await?;
        world.call(&this, "_call_parse", Args::default()).await?;
        let root = world.call(&this, "_pop_message", Args::default()).await?;
        if !(!(world.is_true(&world.get(&this, "_msgstack").await?).await?)) {
            return Err(raised(
                world,
                &call(world, "builtins:AssertionError", Args::default()).await?,
            )
            .await);
        }
        if (equal(
            world,
            &world
                .call(&root, "get_content_maintype", Args::default())
                .await?,
            &text("multipart"),
        )
        .await?)
            && !(world
                .is_true(&world.call(&root, "is_multipart", Args::default()).await?)
                .await?)
            && !(world
                .is_true(&world.get(&this, "_headersonly").await?)
                .await?)
        {
            let defect = call(
                world,
                "email.errors:MultipartInvariantViolationDefect",
                Args::default(),
            )
            .await?;
            world
                .call(
                    &world.get(&this, "policy").await?,
                    "handle_defect",
                    Args::new([root.clone(), defect.clone()]),
                )
                .await?;
        }
        Ok(root.clone())
    })
}

/// `email.feedparser:FeedParser._new_message`
fn feed_parser_new_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut msg = Val::None;
        if world
            .is_true(&world.get(&this, "_old_style_factory").await?)
            .await?
        {
            msg = world.call(&this, "_factory", Args::default()).await?;
        } else {
            msg = world
                .call(
                    &this,
                    "_factory",
                    Args::default().with("policy", world.get(&this, "policy").await?),
                )
                .await?;
        }
        if world.is_true(&world.get(&this, "_cur").await?).await?
            && (equal(
                world,
                &world
                    .call(
                        &world.get(&this, "_cur").await?,
                        "get_content_type",
                        Args::default(),
                    )
                    .await?,
                &text("multipart/digest"),
            )
            .await?)
        {
            world
                .call(
                    &msg,
                    "set_default_type",
                    Args::new([text("message/rfc822")]),
                )
                .await?;
        }
        if world.is_true(&world.get(&this, "_msgstack").await?).await? {
            world
                .call(
                    &item(world, &world.get(&this, "_msgstack").await?, &Val::Int(-1)).await?,
                    "attach",
                    Args::new([msg.clone()]),
                )
                .await?;
        }
        world
            .call(
                &world.get(&this, "_msgstack").await?,
                "append",
                Args::new([msg.clone()]),
            )
            .await?;
        world.set(&this, "_cur", msg.clone()).await?;
        world.set(&this, "_last", msg.clone()).await?;
        Ok(Val::None)
    })
}

/// `email.feedparser:FeedParser._pop_message`
fn feed_parser_pop_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let retval = world
            .call(
                &world.get(&this, "_msgstack").await?,
                "pop",
                Args::default(),
            )
            .await?;
        if world.is_true(&world.get(&this, "_msgstack").await?).await? {
            world
                .set(
                    &this,
                    "_cur",
                    item(world, &world.get(&this, "_msgstack").await?, &Val::Int(-1)).await?,
                )
                .await?;
        } else {
            world.set(&this, "_cur", Val::None).await?;
        }
        Ok(retval.clone())
    })
}

/// `email.feedparser:FeedParser._parsegen`
fn feed_parser_parsegen(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.call(&this, "_new_message", Args::default()).await?;
        let headers = list(vec![]);
        let mut line = Val::None;
        let mut defect = Val::None;
        let mut each_1 = Each::of(world, &world.get(&this, "_input").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            line = thing_2;
            if is_same(
                &line,
                &world.look_up("email.feedparser:NeedMoreData").await?,
            ) {
                locals
                    .give(world.look_up("email.feedparser:NeedMoreData").await?)
                    .await?;
                continue;
            }
            if !(world
                .is_true(
                    &world
                        .call(
                            &world.look_up("email.feedparser:headerRE").await?,
                            "match",
                            Args::new([line.clone()]),
                        )
                        .await?,
                )
                .await?)
            {
                if !(world
                    .is_true(
                        &world
                            .call(
                                &world.look_up("email.feedparser:NLCRE").await?,
                                "match",
                                Args::new([line.clone()]),
                            )
                            .await?,
                    )
                    .await?)
                {
                    defect = call(
                        world,
                        "email.errors:MissingHeaderBodySeparatorDefect",
                        Args::default(),
                    )
                    .await?;
                    world
                        .call(
                            &world.get(&this, "policy").await?,
                            "handle_defect",
                            Args::new([world.get(&this, "_cur").await?, defect.clone()]),
                        )
                        .await?;
                    world
                        .call(
                            &world.get(&this, "_input").await?,
                            "unreadline",
                            Args::new([line.clone()]),
                        )
                        .await?;
                }
                break;
            }
            world
                .call(&headers, "append", Args::new([line.clone()]))
                .await?;
        }
        world
            .call(&this, "_parse_headers", Args::new([headers.clone()]))
            .await?;
        let mut lines = Val::None;
        if world
            .is_true(&world.get(&this, "_headersonly").await?)
            .await?
        {
            lines = list(vec![]);
            loop {
                line = world
                    .call(
                        &world.get(&this, "_input").await?,
                        "readline",
                        Args::default(),
                    )
                    .await?;
                if is_same(
                    &line,
                    &world.look_up("email.feedparser:NeedMoreData").await?,
                ) {
                    locals
                        .give(world.look_up("email.feedparser:NeedMoreData").await?)
                        .await?;
                    continue;
                }
                if equal(world, &line, &text("")).await? {
                    break;
                }
                world
                    .call(&lines, "append", Args::new([line.clone()]))
                    .await?;
            }
            world
                .call(
                    &world.get(&this, "_cur").await?,
                    "set_payload",
                    Args::new([world
                        .call(
                            &world.look_up("email.feedparser:EMPTYSTRING").await?,
                            "join",
                            Args::new([lines.clone()]),
                        )
                        .await?]),
                )
                .await?;
            return Ok(Val::None);
        }
        let mut retval = Val::None;
        if equal(
            world,
            &world
                .call(
                    &world.get(&this, "_cur").await?,
                    "get_content_type",
                    Args::default(),
                )
                .await?,
            &text("message/delivery-status"),
        )
        .await?
        {
            loop {
                world
                    .call(
                        &world.get(&this, "_input").await?,
                        "push_eof_matcher",
                        Args::new([world
                            .get(&world.look_up("email.feedparser:NLCRE").await?, "match")
                            .await?]),
                    )
                    .await?;
                let mut each_3 = Each::of(
                    world,
                    &world.call(&this, "_parsegen", Args::default()).await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    retval = thing_4;
                    if is_same(
                        &retval,
                        &world.look_up("email.feedparser:NeedMoreData").await?,
                    ) {
                        locals
                            .give(world.look_up("email.feedparser:NeedMoreData").await?)
                            .await?;
                        continue;
                    }
                    break;
                }
                world.call(&this, "_pop_message", Args::default()).await?;
                world
                    .call(
                        &world.get(&this, "_input").await?,
                        "pop_eof_matcher",
                        Args::default(),
                    )
                    .await?;
                loop {
                    line = world
                        .call(
                            &world.get(&this, "_input").await?,
                            "readline",
                            Args::default(),
                        )
                        .await?;
                    if is_same(
                        &line,
                        &world.look_up("email.feedparser:NeedMoreData").await?,
                    ) {
                        locals
                            .give(world.look_up("email.feedparser:NeedMoreData").await?)
                            .await?;
                        continue;
                    }
                    break;
                }
                loop {
                    line = world
                        .call(
                            &world.get(&this, "_input").await?,
                            "readline",
                            Args::default(),
                        )
                        .await?;
                    if is_same(
                        &line,
                        &world.look_up("email.feedparser:NeedMoreData").await?,
                    ) {
                        locals
                            .give(world.look_up("email.feedparser:NeedMoreData").await?)
                            .await?;
                        continue;
                    }
                    break;
                }
                if equal(world, &line, &text("")).await? {
                    break;
                }
                world
                    .call(
                        &world.get(&this, "_input").await?,
                        "unreadline",
                        Args::new([line.clone()]),
                    )
                    .await?;
            }
            return Ok(Val::None);
        }
        if equal(
            world,
            &world
                .call(
                    &world.get(&this, "_cur").await?,
                    "get_content_maintype",
                    Args::default(),
                )
                .await?,
            &text("message"),
        )
        .await?
        {
            let mut each_5 = Each::of(
                world,
                &world.call(&this, "_parsegen", Args::default()).await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                retval = thing_6;
                if is_same(
                    &retval,
                    &world.look_up("email.feedparser:NeedMoreData").await?,
                ) {
                    locals
                        .give(world.look_up("email.feedparser:NeedMoreData").await?)
                        .await?;
                    continue;
                }
                break;
            }
            world.call(&this, "_pop_message", Args::default()).await?;
            return Ok(Val::None);
        }
        if equal(
            world,
            &world
                .call(
                    &world.get(&this, "_cur").await?,
                    "get_content_maintype",
                    Args::default(),
                )
                .await?,
            &text("multipart"),
        )
        .await?
        {
            let boundary = world
                .call(
                    &world.get(&this, "_cur").await?,
                    "get_boundary",
                    Args::default(),
                )
                .await?;
            if boundary.is_none() {
                defect = call(
                    world,
                    "email.errors:NoBoundaryInMultipartDefect",
                    Args::default(),
                )
                .await?;
                world
                    .call(
                        &world.get(&this, "policy").await?,
                        "handle_defect",
                        Args::new([world.get(&this, "_cur").await?, defect.clone()]),
                    )
                    .await?;
                lines = list(vec![]);
                let mut each_7 = Each::of(world, &world.get(&this, "_input").await?).await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    line = thing_8;
                    if is_same(
                        &line,
                        &world.look_up("email.feedparser:NeedMoreData").await?,
                    ) {
                        locals
                            .give(world.look_up("email.feedparser:NeedMoreData").await?)
                            .await?;
                        continue;
                    }
                    world
                        .call(&lines, "append", Args::new([line.clone()]))
                        .await?;
                }
                world
                    .call(
                        &world.get(&this, "_cur").await?,
                        "set_payload",
                        Args::new([world
                            .call(
                                &world.look_up("email.feedparser:EMPTYSTRING").await?,
                                "join",
                                Args::new([lines.clone()]),
                            )
                            .await?]),
                    )
                    .await?;
                return Ok(Val::None);
            }
            if !contains(
                world,
                &Val::tuple([text("7bit"), text("8bit"), text("binary")]),
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([world
                                .call(
                                    &world.get(&this, "_cur").await?,
                                    "get",
                                    Args::new([text("content-transfer-encoding"), text("8bit")]),
                                )
                                .await?]),
                        )
                        .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
            {
                defect = call(
                    world,
                    "email.errors:InvalidMultipartContentTransferEncodingDefect",
                    Args::default(),
                )
                .await?;
                world
                    .call(
                        &world.get(&this, "policy").await?,
                        "handle_defect",
                        Args::new([world.get(&this, "_cur").await?, defect.clone()]),
                    )
                    .await?;
            }
            let separator = Shared::of(op(world, Op::Add, &text("--"), &boundary).await?);
            let boundarymatch = world.closure(
                "email.feedparser:FeedParser._parsegen.<locals>.boundarymatch",
                &[],
                feed_parser_parsegen_boundarymatch,
                vec![Param {
                    name: "line",
                    kind: "",
                    default: None,
                }],
                &[("separator", &separator)],
            );
            let mut capturing_preamble = Val::Bool(true);
            let preamble = list(vec![]);
            let mut linesep = Val::Bool(false);
            let mut close_boundary_seen = Val::Bool(false);
            let mut lastline = Val::None;
            let mut eolmo = Val::None;
            let mut epilogue = Val::None;
            let mut end = Val::None;
            let mut payload = Val::None;
            loop {
                line = world
                    .call(
                        &world.get(&this, "_input").await?,
                        "readline",
                        Args::default(),
                    )
                    .await?;
                if is_same(
                    &line,
                    &world.look_up("email.feedparser:NeedMoreData").await?,
                ) {
                    locals
                        .give(world.look_up("email.feedparser:NeedMoreData").await?)
                        .await?;
                    continue;
                }
                if equal(world, &line, &text("")).await? {
                    break;
                }
                let mut mo = world
                    .call(&boundarymatch, "__call__", Args::new([line.clone()]))
                    .await?;
                if world.is_true(&mo).await? {
                    if world
                        .is_true(&world.call(&mo, "group", Args::new([text("end")])).await?)
                        .await?
                    {
                        close_boundary_seen = Val::Bool(true);
                        linesep = world
                            .call(&mo, "group", Args::new([text("linesep")]))
                            .await?;
                        break;
                    }
                    if world.is_true(&capturing_preamble).await? {
                        if world.is_true(&preamble).await? {
                            lastline = item(world, &preamble, &Val::Int(-1)).await?;
                            eolmo = world
                                .call(
                                    &world.look_up("email.feedparser:NLCRE_eol").await?,
                                    "search",
                                    Args::new([lastline.clone()]),
                                )
                                .await?;
                            if world.is_true(&eolmo).await? {
                                let new_9 = item(
                                    world,
                                    &lastline,
                                    &slice(
                                        world,
                                        Val::None,
                                        negative(
                                            world,
                                            &call(
                                                world,
                                                "builtins:len",
                                                Args::new([world
                                                    .call(&eolmo, "group", Args::new([Val::Int(0)]))
                                                    .await?]),
                                            )
                                            .await?,
                                        )
                                        .await?,
                                        Val::None,
                                    )
                                    .await?,
                                )
                                .await?;
                                put_item(world, &preamble, &Val::Int(-1), new_9).await?;
                            }
                            let new_10 = world
                                .call(
                                    &world.look_up("email.feedparser:EMPTYSTRING").await?,
                                    "join",
                                    Args::new([preamble.clone()]),
                                )
                                .await?;
                            world
                                .set(&world.get(&this, "_cur").await?, "preamble", new_10)
                                .await?;
                        }
                        capturing_preamble = Val::Bool(false);
                        world
                            .call(
                                &world.get(&this, "_input").await?,
                                "unreadline",
                                Args::new([line.clone()]),
                            )
                            .await?;
                        continue;
                    }
                    loop {
                        line = world
                            .call(
                                &world.get(&this, "_input").await?,
                                "readline",
                                Args::default(),
                            )
                            .await?;
                        if is_same(
                            &line,
                            &world.look_up("email.feedparser:NeedMoreData").await?,
                        ) {
                            locals
                                .give(world.look_up("email.feedparser:NeedMoreData").await?)
                                .await?;
                            continue;
                        }
                        mo = world
                            .call(&boundarymatch, "__call__", Args::new([line.clone()]))
                            .await?;
                        if !world.is_true(&mo).await? {
                            world
                                .call(
                                    &world.get(&this, "_input").await?,
                                    "unreadline",
                                    Args::new([line.clone()]),
                                )
                                .await?;
                            break;
                        }
                    }
                    world
                        .call(
                            &world.get(&this, "_input").await?,
                            "push_eof_matcher",
                            Args::new([boundarymatch.clone()]),
                        )
                        .await?;
                    let mut each_11 = Each::of(
                        world,
                        &world.call(&this, "_parsegen", Args::default()).await?,
                    )
                    .await?;
                    while let Some(thing_12) = each_11.next(world).await? {
                        retval = thing_12;
                        if is_same(
                            &retval,
                            &world.look_up("email.feedparser:NeedMoreData").await?,
                        ) {
                            locals
                                .give(world.look_up("email.feedparser:NeedMoreData").await?)
                                .await?;
                            continue;
                        }
                        break;
                    }
                    if equal(
                        world,
                        &world
                            .call(
                                &world.get(&this, "_last").await?,
                                "get_content_maintype",
                                Args::default(),
                            )
                            .await?,
                        &text("multipart"),
                    )
                    .await?
                    {
                        epilogue = world.get(&this, "_last.epilogue").await?;
                        if equal(world, &epilogue, &text("")).await? {
                            let new_13 = Val::None;
                            world
                                .set(&world.get(&this, "_last").await?, "epilogue", new_13)
                                .await?;
                        } else if !epilogue.is_none() {
                            mo = world
                                .call(
                                    &world.look_up("email.feedparser:NLCRE_eol").await?,
                                    "search",
                                    Args::new([epilogue.clone()]),
                                )
                                .await?;
                            if world.is_true(&mo).await? {
                                end = call(
                                    world,
                                    "builtins:len",
                                    Args::new([world
                                        .call(&mo, "group", Args::new([Val::Int(0)]))
                                        .await?]),
                                )
                                .await?;
                                let new_14 = item(
                                    world,
                                    &epilogue,
                                    &slice(
                                        world,
                                        Val::None,
                                        negative(world, &end).await?,
                                        Val::None,
                                    )
                                    .await?,
                                )
                                .await?;
                                world
                                    .set(&world.get(&this, "_last").await?, "epilogue", new_14)
                                    .await?;
                            }
                        }
                    } else {
                        payload = world.get(&this, "_last._payload").await?;
                        if world
                            .is_instance(&payload, &world.name("builtins:str")?)
                            .await?
                        {
                            mo = world
                                .call(
                                    &world.look_up("email.feedparser:NLCRE_eol").await?,
                                    "search",
                                    Args::new([payload.clone()]),
                                )
                                .await?;
                            if world.is_true(&mo).await? {
                                payload = item(
                                    world,
                                    &payload,
                                    &slice(
                                        world,
                                        Val::None,
                                        negative(
                                            world,
                                            &call(
                                                world,
                                                "builtins:len",
                                                Args::new([world
                                                    .call(&mo, "group", Args::new([Val::Int(0)]))
                                                    .await?]),
                                            )
                                            .await?,
                                        )
                                        .await?,
                                        Val::None,
                                    )
                                    .await?,
                                )
                                .await?;
                                let new_15 = payload.clone();
                                world
                                    .set(&world.get(&this, "_last").await?, "_payload", new_15)
                                    .await?;
                            }
                        }
                    }
                    world
                        .call(
                            &world.get(&this, "_input").await?,
                            "pop_eof_matcher",
                            Args::default(),
                        )
                        .await?;
                    world.call(&this, "_pop_message", Args::default()).await?;
                    world
                        .set(&this, "_last", world.get(&this, "_cur").await?)
                        .await?;
                } else {
                    if !world.is_true(&capturing_preamble).await? {
                        return Err(raised(
                            world,
                            &call(world, "builtins:AssertionError", Args::default()).await?,
                        )
                        .await);
                    }
                    world
                        .call(&preamble, "append", Args::new([line.clone()]))
                        .await?;
                }
            }
            if world.is_true(&capturing_preamble).await? {
                defect = call(
                    world,
                    "email.errors:StartBoundaryNotFoundDefect",
                    Args::default(),
                )
                .await?;
                world
                    .call(
                        &world.get(&this, "policy").await?,
                        "handle_defect",
                        Args::new([world.get(&this, "_cur").await?, defect.clone()]),
                    )
                    .await?;
                world
                    .call(
                        &world.get(&this, "_cur").await?,
                        "set_payload",
                        Args::new([world
                            .call(
                                &world.look_up("email.feedparser:EMPTYSTRING").await?,
                                "join",
                                Args::new([preamble.clone()]),
                            )
                            .await?]),
                    )
                    .await?;
                epilogue = list(vec![]);
                let mut each_16 = Each::of(world, &world.get(&this, "_input").await?).await?;
                while let Some(thing_17) = each_16.next(world).await? {
                    line = thing_17;
                    if is_same(
                        &line,
                        &world.look_up("email.feedparser:NeedMoreData").await?,
                    ) {
                        locals
                            .give(world.look_up("email.feedparser:NeedMoreData").await?)
                            .await?;
                        continue;
                    }
                }
                let new_18 = world
                    .call(
                        &world.look_up("email.feedparser:EMPTYSTRING").await?,
                        "join",
                        Args::new([epilogue.clone()]),
                    )
                    .await?;
                world
                    .set(&world.get(&this, "_cur").await?, "epilogue", new_18)
                    .await?;
                return Ok(Val::None);
            }
            if !world.is_true(&close_boundary_seen).await? {
                defect = call(
                    world,
                    "email.errors:CloseBoundaryNotFoundDefect",
                    Args::default(),
                )
                .await?;
                world
                    .call(
                        &world.get(&this, "policy").await?,
                        "handle_defect",
                        Args::new([world.get(&this, "_cur").await?, defect.clone()]),
                    )
                    .await?;
                return Ok(Val::None);
            }
            if world.is_true(&linesep).await? {
                epilogue = list(vec![text("")]);
            } else {
                epilogue = list(vec![]);
            }
            let mut each_19 = Each::of(world, &world.get(&this, "_input").await?).await?;
            while let Some(thing_20) = each_19.next(world).await? {
                line = thing_20;
                if is_same(
                    &line,
                    &world.look_up("email.feedparser:NeedMoreData").await?,
                ) {
                    locals
                        .give(world.look_up("email.feedparser:NeedMoreData").await?)
                        .await?;
                    continue;
                }
                world
                    .call(&epilogue, "append", Args::new([line.clone()]))
                    .await?;
            }
            if world.is_true(&epilogue).await? {
                let firstline = item(world, &epilogue, &Val::Int(0)).await?;
                let bolmo = world
                    .call(
                        &world.look_up("email.feedparser:NLCRE_bol").await?,
                        "match",
                        Args::new([firstline.clone()]),
                    )
                    .await?;
                if world.is_true(&bolmo).await? {
                    put_item(
                        world,
                        &epilogue,
                        &Val::Int(0),
                        item(
                            world,
                            &firstline,
                            &slice(
                                world,
                                call(
                                    world,
                                    "builtins:len",
                                    Args::new([world
                                        .call(&bolmo, "group", Args::new([Val::Int(0)]))
                                        .await?]),
                                )
                                .await?,
                                Val::None,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                    )
                    .await?;
                }
            }
            let new_21 = world
                .call(
                    &world.look_up("email.feedparser:EMPTYSTRING").await?,
                    "join",
                    Args::new([epilogue.clone()]),
                )
                .await?;
            world
                .set(&world.get(&this, "_cur").await?, "epilogue", new_21)
                .await?;
            return Ok(Val::None);
        }
        lines = list(vec![]);
        let mut each_22 = Each::of(world, &world.get(&this, "_input").await?).await?;
        while let Some(thing_23) = each_22.next(world).await? {
            line = thing_23;
            if is_same(
                &line,
                &world.look_up("email.feedparser:NeedMoreData").await?,
            ) {
                locals
                    .give(world.look_up("email.feedparser:NeedMoreData").await?)
                    .await?;
                continue;
            }
            world
                .call(&lines, "append", Args::new([line.clone()]))
                .await?;
        }
        world
            .call(
                &world.get(&this, "_cur").await?,
                "set_payload",
                Args::new([world
                    .call(
                        &world.look_up("email.feedparser:EMPTYSTRING").await?,
                        "join",
                        Args::new([lines.clone()]),
                    )
                    .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `email.feedparser:FeedParser._parsegen.<locals>.boundarymatch`
fn feed_parser_parsegen_boundarymatch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let line = locals.take("line");
        let separator = locals.shared("separator");
        if !(world
            .is_true(
                &world
                    .call(&line, "startswith", Args::new([separator.get()]))
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        world
            .call(
                &world.look_up("email.feedparser:boundaryendRE").await?,
                "match",
                Args::new([
                    line.clone(),
                    call(world, "builtins:len", Args::new([separator.get()])).await?,
                ]),
            )
            .await
    })
}

/// `email.feedparser:FeedParser._parse_headers`
fn feed_parser_parse_headers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let lines = locals.take("lines");
        let mut lastheader = text("");
        let mut lastvalue = list(vec![]);
        let mut defect = Val::None;
        let mut mo = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([lines.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let lineno = part_3;
            let mut line = part_4;
            if contains(
                world,
                &text(" \t"),
                &item(world, &line, &Val::Int(0)).await?,
            )
            .await?
            {
                if !world.is_true(&lastheader).await? {
                    defect = call(
                        world,
                        "email.errors:FirstHeaderLineIsContinuationDefect",
                        Args::new([line.clone()]),
                    )
                    .await?;
                    world
                        .call(
                            &world.get(&this, "policy").await?,
                            "handle_defect",
                            Args::new([world.get(&this, "_cur").await?, defect.clone()]),
                        )
                        .await?;
                    continue;
                }
                world
                    .call(&lastvalue, "append", Args::new([line.clone()]))
                    .await?;
                continue;
            }
            if world.is_true(&lastheader).await? {
                world
                    .call(
                        &world.get(&this, "_cur").await?,
                        "set_raw",
                        Args::default()
                            .all(
                                &world
                                    .call(
                                        &world.get(&this, "policy").await?,
                                        "header_source_parse",
                                        Args::new([lastvalue.clone()]),
                                    )
                                    .await?,
                                world,
                            )
                            .await?,
                    )
                    .await?;
                let [part_5, part_6] = unpack(world, &Val::tuple([text(""), list(vec![])])).await?;
                lastheader = part_5;
                lastvalue = part_6;
            }
            if world
                .is_true(
                    &world
                        .call(&line, "startswith", Args::new([text("From ")]))
                        .await?,
                )
                .await?
            {
                if equal(world, &lineno, &Val::Int(0)).await? {
                    mo = world
                        .call(
                            &world.look_up("email.feedparser:NLCRE_eol").await?,
                            "search",
                            Args::new([line.clone()]),
                        )
                        .await?;
                    if world.is_true(&mo).await? {
                        line = item(
                            world,
                            &line,
                            &slice(
                                world,
                                Val::None,
                                negative(
                                    world,
                                    &call(
                                        world,
                                        "builtins:len",
                                        Args::new([world
                                            .call(&mo, "group", Args::new([Val::Int(0)]))
                                            .await?]),
                                    )
                                    .await?,
                                )
                                .await?,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?;
                    }
                    world
                        .call(
                            &world.get(&this, "_cur").await?,
                            "set_unixfrom",
                            Args::new([line.clone()]),
                        )
                        .await?;
                    continue;
                } else if equal(
                    world,
                    &lineno,
                    &op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:len", Args::new([lines.clone()])).await?,
                        &Val::Int(1),
                    )
                    .await?,
                )
                .await?
                {
                    world
                        .call(
                            &world.get(&this, "_input").await?,
                            "unreadline",
                            Args::new([line.clone()]),
                        )
                        .await?;
                    return Ok(Val::None);
                } else {
                    defect = call(
                        world,
                        "email.errors:MisplacedEnvelopeHeaderDefect",
                        Args::new([line.clone()]),
                    )
                    .await?;
                    world
                        .call(
                            &world.get(&this, "policy").await?,
                            "handle_defect",
                            Args::new([world.get(&this, "_cur").await?, defect.clone()]),
                        )
                        .await?;
                    continue;
                }
            }
            let i = world.call(&line, "find", Args::new([text(":")])).await?;
            if equal(world, &i, &Val::Int(0)).await? {
                defect = call(
                    world,
                    "email.errors:InvalidHeaderDefect",
                    Args::new([text("Missing header name.")]),
                )
                .await?;
                world
                    .call(
                        &world.get(&this, "policy").await?,
                        "handle_defect",
                        Args::new([world.get(&this, "_cur").await?, defect.clone()]),
                    )
                    .await?;
                continue;
            }
            if !(ordered(world, &i, &Val::Int(0), std::cmp::Ordering::is_gt).await?) {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:AssertionError",
                        Args::new([text("_parse_headers fed line with no : and no leading WS")]),
                    )
                    .await?,
                )
                .await);
            }
            lastheader = item(
                world,
                &line,
                &slice(world, Val::None, i.clone(), Val::None).await?,
            )
            .await?;
            lastvalue = list(vec![line.clone()]);
        }
        if world.is_true(&lastheader).await? {
            world
                .call(
                    &world.get(&this, "_cur").await?,
                    "set_raw",
                    Args::default()
                        .all(
                            &world
                                .call(
                                    &world.get(&this, "policy").await?,
                                    "header_source_parse",
                                    Args::new([lastvalue.clone()]),
                                )
                                .await?,
                            world,
                        )
                        .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "email.feedparser:BufferedSubFile.__init__",
        buffered_sub_file_init
    ),
    code!(
        "email.feedparser:BufferedSubFile.push_eof_matcher",
        buffered_sub_file_push_eof_matcher
    ),
    code!(
        "email.feedparser:BufferedSubFile.pop_eof_matcher",
        buffered_sub_file_pop_eof_matcher
    ),
    code!(
        "email.feedparser:BufferedSubFile.close",
        buffered_sub_file_close
    ),
    code!(
        "email.feedparser:BufferedSubFile.readline",
        buffered_sub_file_readline
    ),
    code!(
        "email.feedparser:BufferedSubFile.unreadline",
        buffered_sub_file_unreadline
    ),
    code!(
        "email.feedparser:BufferedSubFile.push",
        buffered_sub_file_push
    ),
    code!(
        "email.feedparser:BufferedSubFile.pushlines",
        buffered_sub_file_pushlines
    ),
    code!(
        "email.feedparser:BufferedSubFile.__iter__",
        buffered_sub_file_iter
    ),
    code!(
        "email.feedparser:BufferedSubFile.__next__",
        buffered_sub_file_next
    ),
    code!("email.feedparser:FeedParser.__init__", feed_parser_init),
    code!(
        "email.feedparser:FeedParser._set_headersonly",
        feed_parser_set_headersonly
    ),
    code!("email.feedparser:FeedParser.feed", feed_parser_feed),
    code!(
        "email.feedparser:FeedParser._call_parse",
        feed_parser_call_parse
    ),
    code!("email.feedparser:FeedParser.close", feed_parser_close),
    code!(
        "email.feedparser:FeedParser._new_message",
        feed_parser_new_message
    ),
    code!(
        "email.feedparser:FeedParser._pop_message",
        feed_parser_pop_message
    ),
    code!(
        "email.feedparser:FeedParser._parsegen",
        feed_parser_parsegen
    ),
    code!(
        "email.feedparser:FeedParser._parse_headers",
        feed_parser_parse_headers
    ),
];
