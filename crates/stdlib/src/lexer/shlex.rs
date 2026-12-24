//! `shlex` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `shlex:shlex.__init__`
fn shlex_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut instream = locals.take("instream");
        let infile = locals.take("infile");
        let posix = locals.take("posix");
        let mut punctuation_chars = locals.take("punctuation_chars");
        let deque = world.look_up("collections:deque").await?;
        if world
            .is_instance(&instream, &world.name("builtins:str")?)
            .await?
        {
            instream = call(world, "shlex:StringIO", Args::new([instream.clone()])).await?;
        }
        if !instream.is_none() {
            world.set(&this, "instream", instream.clone()).await?;
            world.set(&this, "infile", infile.clone()).await?;
        } else {
            world
                .set(&this, "instream", world.look_up("sys:stdin").await?)
                .await?;
            world.set(&this, "infile", Val::None).await?;
        }
        world.set(&this, "posix", posix.clone()).await?;
        if world.is_true(&posix).await? {
            world.set(&this, "eof", Val::None).await?;
        } else {
            world.set(&this, "eof", text("")).await?;
        }
        world.set(&this, "commenters", text("#")).await?;
        world
            .set(
                &this,
                "wordchars",
                text("abcdfeghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_"),
            )
            .await?;
        if world.is_true(&world.get(&this, "posix").await?).await? {
            let own_1 = this.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_1, "wordchars").await?,
                &text("ßàáâãäåæçèéêëìíîïðñòóôõöøùúûüýþÿÀÁÂÃÄÅÆÇÈÉÊËÌÍÎÏÐÑÒÓÔÕÖØÙÚÛÜÝÞ"),
            )
            .await?;
            world.set(&own_1, "wordchars", new).await?;
        }
        world.set(&this, "whitespace", text(" \t\r\n")).await?;
        world
            .set(&this, "whitespace_split", Val::Bool(false))
            .await?;
        world.set(&this, "quotes", text("'\"")).await?;
        world.set(&this, "escape", text("\\")).await?;
        world.set(&this, "escapedquotes", text("\"")).await?;
        world.set(&this, "state", text(" ")).await?;
        world
            .set(
                &this,
                "pushback",
                world.call(&deque, "__call__", Args::default()).await?,
            )
            .await?;
        world.set(&this, "lineno", Val::Int(1)).await?;
        world.set(&this, "debug", Val::Int(0)).await?;
        world.set(&this, "token", text("")).await?;
        world
            .set(
                &this,
                "filestack",
                world.call(&deque, "__call__", Args::default()).await?,
            )
            .await?;
        world.set(&this, "source", Val::None).await?;
        if !world.is_true(&punctuation_chars).await? {
            punctuation_chars = text("");
        } else if matches!(punctuation_chars.clone(), Val::Bool(true)) {
            punctuation_chars = text("();<>|&");
        }
        world
            .set(&this, "_punctuation_chars", punctuation_chars.clone())
            .await?;
        if world.is_true(&punctuation_chars).await? {
            world
                .set(
                    &this,
                    "_pushback_chars",
                    world.call(&deque, "__call__", Args::default()).await?,
                )
                .await?;
            let own_2 = this.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_2, "wordchars").await?,
                &text("~-./*?="),
            )
            .await?;
            world.set(&own_2, "wordchars", new).await?;
            let t = world
                .call(
                    &world.get(&this, "wordchars").await?,
                    "maketrans",
                    Args::new([world
                        .call(
                            &world.name("builtins:dict")?,
                            "fromkeys",
                            Args::new([punctuation_chars.clone()]),
                        )
                        .await?]),
                )
                .await?;
            world
                .set(
                    &this,
                    "wordchars",
                    world
                        .call(
                            &world.get(&this, "wordchars").await?,
                            "translate",
                            Args::new([t.clone()]),
                        )
                        .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `shlex:shlex.punctuation_chars`
fn shlex_punctuation_chars(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.get(&this, "_punctuation_chars").await
    })
}

/// `shlex:shlex.push_token`
fn shlex_push_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let tok = locals.take("tok");
        if ordered(
            world,
            &world.get(&this, "debug").await?,
            &Val::Int(1),
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([op(
                    world,
                    Op::Add,
                    &text("shlex: pushing token "),
                    &call(world, "builtins:repr", Args::new([tok.clone()])).await?,
                )
                .await?]),
            )
            .await?;
        }
        world
            .call(
                &world.get(&this, "pushback").await?,
                "appendleft",
                Args::new([tok.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `shlex:shlex.push_source`
fn shlex_push_source(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut newstream = locals.take("newstream");
        let newfile = locals.take("newfile");
        if world
            .is_instance(&newstream, &world.name("builtins:str")?)
            .await?
        {
            newstream = call(world, "shlex:StringIO", Args::new([newstream.clone()])).await?;
        }
        world
            .call(
                &world.get(&this, "filestack").await?,
                "appendleft",
                Args::new([Val::tuple([
                    world.get(&this, "infile").await?,
                    world.get(&this, "instream").await?,
                    world.get(&this, "lineno").await?,
                ])]),
            )
            .await?;
        world.set(&this, "infile", newfile.clone()).await?;
        world.set(&this, "instream", newstream.clone()).await?;
        world.set(&this, "lineno", Val::Int(1)).await?;
        if world.is_true(&world.get(&this, "debug").await?).await? {
            if !newfile.is_none() {
                call(
                    world,
                    "builtins:print",
                    Args::new([op(
                        world,
                        Op::Mod,
                        &text("shlex: pushing to file %s"),
                        &Val::tuple([world.get(&this, "infile").await?]),
                    )
                    .await?]),
                )
                .await?;
            } else {
                call(
                    world,
                    "builtins:print",
                    Args::new([op(
                        world,
                        Op::Mod,
                        &text("shlex: pushing to stream %s"),
                        &Val::tuple([world.get(&this, "instream").await?]),
                    )
                    .await?]),
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `shlex:shlex.pop_source`
fn shlex_pop_source(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.get(&this, "instream").await?,
                "close",
                Args::default(),
            )
            .await?;
        let [part_1, part_2, part_3] = unpack(
            world,
            &world
                .call(
                    &world.get(&this, "filestack").await?,
                    "popleft",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        world.set(&this, "infile", part_1).await?;
        world.set(&this, "instream", part_2).await?;
        world.set(&this, "lineno", part_3).await?;
        if world.is_true(&world.get(&this, "debug").await?).await? {
            call(
                world,
                "builtins:print",
                Args::new([op(
                    world,
                    Op::Mod,
                    &text("shlex: popping to %s, line %d"),
                    &Val::tuple([
                        world.get(&this, "instream").await?,
                        world.get(&this, "lineno").await?,
                    ]),
                )
                .await?]),
            )
            .await?;
        }
        world.set(&this, "state", text(" ")).await?;
        Ok(Val::None)
    })
}

/// `shlex:shlex.get_token`
fn shlex_get_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.is_true(&world.get(&this, "pushback").await?).await? {
            let tok = world
                .call(
                    &world.get(&this, "pushback").await?,
                    "popleft",
                    Args::default(),
                )
                .await?;
            if ordered(
                world,
                &world.get(&this, "debug").await?,
                &Val::Int(1),
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                call(
                    world,
                    "builtins:print",
                    Args::new([op(
                        world,
                        Op::Add,
                        &text("shlex: popping token "),
                        &call(world, "builtins:repr", Args::new([tok.clone()])).await?,
                    )
                    .await?]),
                )
                .await?;
            }
            return Ok(tok.clone());
        }
        let mut raw = world.call(&this, "read_token", Args::default()).await?;
        if !world.get(&this, "source").await?.is_none() {
            let mut newfile = Val::None;
            let mut newstream = Val::None;
            while equal(world, &raw, &world.get(&this, "source").await?).await? {
                let spec = world
                    .call(
                        &this,
                        "sourcehook",
                        Args::new([world.call(&this, "read_token", Args::default()).await?]),
                    )
                    .await?;
                if world.is_true(&spec).await? {
                    let [part_1, part_2] = unpack(world, &spec).await?;
                    newfile = part_1;
                    newstream = part_2;
                    world
                        .call(
                            &this,
                            "push_source",
                            Args::new([newstream.clone(), newfile.clone()]),
                        )
                        .await?;
                }
                raw = world.call(&this, "get_token", Args::default()).await?;
            }
        }
        while equal(world, &raw, &world.get(&this, "eof").await?).await? {
            if !(world.is_true(&world.get(&this, "filestack").await?).await?) {
                return world.get(&this, "eof").await;
            } else {
                world.call(&this, "pop_source", Args::default()).await?;
                raw = world.call(&this, "get_token", Args::default()).await?;
            }
        }
        if ordered(
            world,
            &world.get(&this, "debug").await?,
            &Val::Int(1),
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            if !equal(world, &raw, &world.get(&this, "eof").await?).await? {
                call(
                    world,
                    "builtins:print",
                    Args::new([op(
                        world,
                        Op::Add,
                        &text("shlex: token="),
                        &call(world, "builtins:repr", Args::new([raw.clone()])).await?,
                    )
                    .await?]),
                )
                .await?;
            } else {
                call(
                    world,
                    "builtins:print",
                    Args::new([text("shlex: token=EOF")]),
                )
                .await?;
            }
        }
        Ok(raw.clone())
    })
}

/// `shlex:shlex.read_token`
fn shlex_read_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut quoted = Val::Bool(false);
        let mut escapedstate = text(" ");
        let mut nextchar = Val::None;
        loop {
            if world
                .is_true(&world.get(&this, "punctuation_chars").await?)
                .await?
                && world
                    .is_true(&world.get(&this, "_pushback_chars").await?)
                    .await?
            {
                nextchar = world
                    .call(
                        &world.get(&this, "_pushback_chars").await?,
                        "pop",
                        Args::default(),
                    )
                    .await?;
            } else {
                nextchar = world
                    .call(
                        &world.get(&this, "instream").await?,
                        "read",
                        Args::new([Val::Int(1)]),
                    )
                    .await?;
            }
            if equal(world, &nextchar, &text("\n")).await? {
                let own_1 = this.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_1, "lineno").await?,
                    &Val::Int(1),
                )
                .await?;
                world.set(&own_1, "lineno", new).await?;
            }
            if ordered(
                world,
                &world.get(&this, "debug").await?,
                &Val::Int(3),
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                call(
                    world,
                    "builtins:print",
                    Args::new([op(
                        world,
                        Op::Mod,
                        &text("shlex: in state %r I see character: %r"),
                        &Val::tuple([world.get(&this, "state").await?, nextchar.clone()]),
                    )
                    .await?]),
                )
                .await?;
            }
            if world.get(&this, "state").await?.is_none() {
                world.set(&this, "token", text("")).await?;
                break;
            } else if equal(world, &world.get(&this, "state").await?, &text(" ")).await? {
                if !world.is_true(&nextchar).await? {
                    world.set(&this, "state", Val::None).await?;
                    break;
                } else if contains(world, &world.get(&this, "whitespace").await?, &nextchar).await?
                {
                    if ordered(
                        world,
                        &world.get(&this, "debug").await?,
                        &Val::Int(2),
                        std::cmp::Ordering::is_ge,
                    )
                    .await?
                    {
                        call(
                            world,
                            "builtins:print",
                            Args::new([text("shlex: I see whitespace in whitespace state")]),
                        )
                        .await?;
                    }
                    if world.is_true(&world.get(&this, "token").await?).await?
                        || (world.is_true(&world.get(&this, "posix").await?).await?
                            && world.is_true(&quoted).await?)
                    {
                        break;
                    } else {
                        continue;
                    }
                } else if contains(world, &world.get(&this, "commenters").await?, &nextchar).await?
                {
                    world
                        .call(
                            &world.get(&this, "instream").await?,
                            "readline",
                            Args::default(),
                        )
                        .await?;
                    let own_2 = this.clone();
                    let new = change(
                        world,
                        Op::Add,
                        &world.get(&own_2, "lineno").await?,
                        &Val::Int(1),
                    )
                    .await?;
                    world.set(&own_2, "lineno", new).await?;
                } else if world.is_true(&world.get(&this, "posix").await?).await?
                    && (contains(world, &world.get(&this, "escape").await?, &nextchar).await?)
                {
                    escapedstate = text("a");
                    world.set(&this, "state", nextchar.clone()).await?;
                } else if contains(world, &world.get(&this, "wordchars").await?, &nextchar).await? {
                    world.set(&this, "token", nextchar.clone()).await?;
                    world.set(&this, "state", text("a")).await?;
                } else if contains(
                    world,
                    &world.get(&this, "punctuation_chars").await?,
                    &nextchar,
                )
                .await?
                {
                    world.set(&this, "token", nextchar.clone()).await?;
                    world.set(&this, "state", text("c")).await?;
                } else if contains(world, &world.get(&this, "quotes").await?, &nextchar).await? {
                    if !(world.is_true(&world.get(&this, "posix").await?).await?) {
                        world.set(&this, "token", nextchar.clone()).await?;
                    }
                    world.set(&this, "state", nextchar.clone()).await?;
                } else if world
                    .is_true(&world.get(&this, "whitespace_split").await?)
                    .await?
                {
                    world.set(&this, "token", nextchar.clone()).await?;
                    world.set(&this, "state", text("a")).await?;
                } else {
                    world.set(&this, "token", nextchar.clone()).await?;
                    if world.is_true(&world.get(&this, "token").await?).await?
                        || (world.is_true(&world.get(&this, "posix").await?).await?
                            && world.is_true(&quoted).await?)
                    {
                        break;
                    } else {
                        continue;
                    }
                }
            } else if contains(
                world,
                &world.get(&this, "quotes").await?,
                &world.get(&this, "state").await?,
            )
            .await?
            {
                quoted = Val::Bool(true);
                if !world.is_true(&nextchar).await? {
                    if ordered(
                        world,
                        &world.get(&this, "debug").await?,
                        &Val::Int(2),
                        std::cmp::Ordering::is_ge,
                    )
                    .await?
                    {
                        call(
                            world,
                            "builtins:print",
                            Args::new([text("shlex: I see EOF in quotes state")]),
                        )
                        .await?;
                    }
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([text("No closing quotation")]),
                        )
                        .await?,
                    )
                    .await);
                }
                if equal(world, &nextchar, &world.get(&this, "state").await?).await? {
                    if !(world.is_true(&world.get(&this, "posix").await?).await?) {
                        let own_3 = this.clone();
                        let new = change(
                            world,
                            Op::Add,
                            &world.get(&own_3, "token").await?,
                            &nextchar,
                        )
                        .await?;
                        world.set(&own_3, "token", new).await?;
                        world.set(&this, "state", text(" ")).await?;
                        break;
                    } else {
                        world.set(&this, "state", text("a")).await?;
                    }
                } else if world.is_true(&world.get(&this, "posix").await?).await?
                    && (contains(world, &world.get(&this, "escape").await?, &nextchar).await?)
                    && (contains(
                        world,
                        &world.get(&this, "escapedquotes").await?,
                        &world.get(&this, "state").await?,
                    )
                    .await?)
                {
                    escapedstate = world.get(&this, "state").await?;
                    world.set(&this, "state", nextchar.clone()).await?;
                } else {
                    let own_4 = this.clone();
                    let new = change(
                        world,
                        Op::Add,
                        &world.get(&own_4, "token").await?,
                        &nextchar,
                    )
                    .await?;
                    world.set(&own_4, "token", new).await?;
                }
            } else if contains(
                world,
                &world.get(&this, "escape").await?,
                &world.get(&this, "state").await?,
            )
            .await?
            {
                if !world.is_true(&nextchar).await? {
                    if ordered(
                        world,
                        &world.get(&this, "debug").await?,
                        &Val::Int(2),
                        std::cmp::Ordering::is_ge,
                    )
                    .await?
                    {
                        call(
                            world,
                            "builtins:print",
                            Args::new([text("shlex: I see EOF in escape state")]),
                        )
                        .await?;
                    }
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([text("No escaped character")]),
                        )
                        .await?,
                    )
                    .await);
                }
                if (contains(world, &world.get(&this, "quotes").await?, &escapedstate).await?)
                    && (!equal(world, &nextchar, &world.get(&this, "state").await?).await?)
                    && (!equal(world, &nextchar, &escapedstate).await?)
                {
                    let own_5 = this.clone();
                    let new = change(
                        world,
                        Op::Add,
                        &world.get(&own_5, "token").await?,
                        &world.get(&this, "state").await?,
                    )
                    .await?;
                    world.set(&own_5, "token", new).await?;
                }
                let own_6 = this.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_6, "token").await?,
                    &nextchar,
                )
                .await?;
                world.set(&own_6, "token", new).await?;
                world.set(&this, "state", escapedstate.clone()).await?;
            } else if contains(
                world,
                &Val::tuple([text("a"), text("c")]),
                &world.get(&this, "state").await?,
            )
            .await?
            {
                if !world.is_true(&nextchar).await? {
                    world.set(&this, "state", Val::None).await?;
                    break;
                } else if contains(world, &world.get(&this, "whitespace").await?, &nextchar).await?
                {
                    if ordered(
                        world,
                        &world.get(&this, "debug").await?,
                        &Val::Int(2),
                        std::cmp::Ordering::is_ge,
                    )
                    .await?
                    {
                        call(
                            world,
                            "builtins:print",
                            Args::new([text("shlex: I see whitespace in word state")]),
                        )
                        .await?;
                    }
                    world.set(&this, "state", text(" ")).await?;
                    if world.is_true(&world.get(&this, "token").await?).await?
                        || (world.is_true(&world.get(&this, "posix").await?).await?
                            && world.is_true(&quoted).await?)
                    {
                        break;
                    } else {
                        continue;
                    }
                } else if contains(world, &world.get(&this, "commenters").await?, &nextchar).await?
                {
                    world
                        .call(
                            &world.get(&this, "instream").await?,
                            "readline",
                            Args::default(),
                        )
                        .await?;
                    let own_7 = this.clone();
                    let new = change(
                        world,
                        Op::Add,
                        &world.get(&own_7, "lineno").await?,
                        &Val::Int(1),
                    )
                    .await?;
                    world.set(&own_7, "lineno", new).await?;
                    if world.is_true(&world.get(&this, "posix").await?).await? {
                        world.set(&this, "state", text(" ")).await?;
                        if world.is_true(&world.get(&this, "token").await?).await?
                            || (world.is_true(&world.get(&this, "posix").await?).await?
                                && world.is_true(&quoted).await?)
                        {
                            break;
                        } else {
                            continue;
                        }
                    }
                } else if equal(world, &world.get(&this, "state").await?, &text("c")).await? {
                    if contains(
                        world,
                        &world.get(&this, "punctuation_chars").await?,
                        &nextchar,
                    )
                    .await?
                    {
                        let own_8 = this.clone();
                        let new = change(
                            world,
                            Op::Add,
                            &world.get(&own_8, "token").await?,
                            &nextchar,
                        )
                        .await?;
                        world.set(&own_8, "token", new).await?;
                    } else {
                        if !contains(world, &world.get(&this, "whitespace").await?, &nextchar)
                            .await?
                        {
                            world
                                .call(
                                    &world.get(&this, "_pushback_chars").await?,
                                    "append",
                                    Args::new([nextchar.clone()]),
                                )
                                .await?;
                        }
                        world.set(&this, "state", text(" ")).await?;
                        break;
                    }
                } else if world.is_true(&world.get(&this, "posix").await?).await?
                    && (contains(world, &world.get(&this, "quotes").await?, &nextchar).await?)
                {
                    world.set(&this, "state", nextchar.clone()).await?;
                } else if world.is_true(&world.get(&this, "posix").await?).await?
                    && (contains(world, &world.get(&this, "escape").await?, &nextchar).await?)
                {
                    escapedstate = text("a");
                    world.set(&this, "state", nextchar.clone()).await?;
                } else if (contains(world, &world.get(&this, "wordchars").await?, &nextchar)
                    .await?)
                    || (contains(world, &world.get(&this, "quotes").await?, &nextchar).await?)
                    || (world
                        .is_true(&world.get(&this, "whitespace_split").await?)
                        .await?
                        && (!contains(
                            world,
                            &world.get(&this, "punctuation_chars").await?,
                            &nextchar,
                        )
                        .await?))
                {
                    let own_9 = this.clone();
                    let new = change(
                        world,
                        Op::Add,
                        &world.get(&own_9, "token").await?,
                        &nextchar,
                    )
                    .await?;
                    world.set(&own_9, "token", new).await?;
                } else {
                    if world
                        .is_true(&world.get(&this, "punctuation_chars").await?)
                        .await?
                    {
                        world
                            .call(
                                &world.get(&this, "_pushback_chars").await?,
                                "append",
                                Args::new([nextchar.clone()]),
                            )
                            .await?;
                    } else {
                        world
                            .call(
                                &world.get(&this, "pushback").await?,
                                "appendleft",
                                Args::new([nextchar.clone()]),
                            )
                            .await?;
                    }
                    if ordered(
                        world,
                        &world.get(&this, "debug").await?,
                        &Val::Int(2),
                        std::cmp::Ordering::is_ge,
                    )
                    .await?
                    {
                        call(
                            world,
                            "builtins:print",
                            Args::new([text("shlex: I see punctuation in word state")]),
                        )
                        .await?;
                    }
                    world.set(&this, "state", text(" ")).await?;
                    if world.is_true(&world.get(&this, "token").await?).await?
                        || (world.is_true(&world.get(&this, "posix").await?).await?
                            && world.is_true(&quoted).await?)
                    {
                        break;
                    } else {
                        continue;
                    }
                }
            }
        }
        let mut result = world.get(&this, "token").await?;
        world.set(&this, "token", text("")).await?;
        if world.is_true(&world.get(&this, "posix").await?).await?
            && !world.is_true(&quoted).await?
            && (equal(world, &result, &text("")).await?)
        {
            result = Val::None;
        }
        if ordered(
            world,
            &world.get(&this, "debug").await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            if world.is_true(&result).await? {
                call(
                    world,
                    "builtins:print",
                    Args::new([op(
                        world,
                        Op::Add,
                        &text("shlex: raw token="),
                        &call(world, "builtins:repr", Args::new([result.clone()])).await?,
                    )
                    .await?]),
                )
                .await?;
            } else {
                call(
                    world,
                    "builtins:print",
                    Args::new([text("shlex: raw token=EOF")]),
                )
                .await?;
            }
        }
        Ok(result.clone())
    })
}

/// `shlex:shlex.sourcehook`
fn shlex_sourcehook(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut newfile = locals.take("newfile");
        let os = world.look_up("os").await?;
        if equal(
            world,
            &item(world, &newfile, &Val::Int(0)).await?,
            &text("\""),
        )
        .await?
        {
            newfile = item(
                world,
                &newfile,
                &slice(world, Val::Int(1), Val::Int(-1), Val::None).await?,
            )
            .await?;
        }
        if world
            .is_instance(
                &world.get(&this, "infile").await?,
                &world.name("builtins:str")?,
            )
            .await?
            && !(world
                .is_true(
                    &world
                        .call(
                            &world.get(&os, "path").await?,
                            "isabs",
                            Args::new([newfile.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            newfile = world
                .call(
                    &world.get(&os, "path").await?,
                    "join",
                    Args::new([
                        world
                            .call(
                                &world.get(&os, "path").await?,
                                "dirname",
                                Args::new([world.get(&this, "infile").await?]),
                            )
                            .await?,
                        newfile.clone(),
                    ]),
                )
                .await?;
        }
        Ok(Val::tuple([
            newfile.clone(),
            call(
                world,
                "builtins:open",
                Args::new([newfile.clone(), text("r")]),
            )
            .await?,
        ]))
    })
}

/// `shlex:shlex.error_leader`
fn shlex_error_leader(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut infile = locals.take("infile");
        let mut lineno = locals.take("lineno");
        if infile.is_none() {
            infile = world.get(&this, "infile").await?;
        }
        if lineno.is_none() {
            lineno = world.get(&this, "lineno").await?;
        }
        op(
            world,
            Op::Mod,
            &text("\"%s\", line %d: "),
            &Val::tuple([infile.clone(), lineno.clone()]),
        )
        .await
    })
}

/// `shlex:shlex.__iter__`
fn shlex_iter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let this = locals.take("self");
        Ok(this.clone())
    })
}

/// `shlex:shlex.__next__`
fn shlex_next(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let token = world.call(&this, "get_token", Args::default()).await?;
        if equal(world, &token, &world.get(&this, "eof").await?).await? {
            return Err(raised(world, &world.name("builtins:StopIteration")?).await);
        }
        Ok(token.clone())
    })
}

/// `shlex:_print_tokens`
fn print_tokens(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lexer = locals.take("lexer");
        let mut tt = Val::None;
        while world
            .is_true(&{
                tt = world.call(&lexer, "get_token", Args::default()).await?;
                tt.clone()
            })
            .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([op(
                    world,
                    Op::Add,
                    &text("Token: "),
                    &call(world, "builtins:repr", Args::new([tt.clone()])).await?,
                )
                .await?]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("shlex:shlex.__init__", shlex_init),
    code!("shlex:shlex.punctuation_chars", shlex_punctuation_chars),
    code!("shlex:shlex.push_token", shlex_push_token),
    code!("shlex:shlex.push_source", shlex_push_source),
    code!("shlex:shlex.pop_source", shlex_pop_source),
    code!("shlex:shlex.get_token", shlex_get_token),
    code!("shlex:shlex.read_token", shlex_read_token),
    code!("shlex:shlex.sourcehook", shlex_sourcehook),
    code!("shlex:shlex.error_leader", shlex_error_leader),
    code!("shlex:shlex.__iter__", shlex_iter),
    code!("shlex:shlex.__next__", shlex_next),
    code!("shlex:_print_tokens", print_tokens),
];
