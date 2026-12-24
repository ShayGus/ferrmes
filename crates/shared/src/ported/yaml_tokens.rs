//! `ruamel.yaml.tokens` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `ruamel.yaml.tokens:Token.__init__`
fn token_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let start_mark = locals.take("start_mark");
        let end_mark = locals.take("end_mark");
        world.set(&this, "start_mark", start_mark.clone()).await?;
        world.set(&this, "end_mark", end_mark.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.tokens:Token.__repr__`
fn token_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let attributes = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &world.get(&this, "__slots__").await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let key = thing_3;
                if !(!(world
                    .is_true(
                        &world
                            .call(&key, "endswith", Args::new([text("_mark")]))
                            .await?,
                    )
                    .await?))
                {
                    continue;
                }
                all_1.push(key.clone());
            }
            all_1
        });
        world.call(&attributes, "sort", Args::default()).await?;
        let arguments = list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &attributes).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let key = thing_6;
                all_4.push({
                    let mut shown_7 = String::new();
                    shown_7 += &shown(world, &key, 's', "").await?;
                    shown_7.push_str("=");
                    shown_7 += &shown(
                        world,
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([this.clone(), key.clone()]),
                        )
                        .await?,
                        'r',
                        "",
                    )
                    .await?;
                    Val::from(shown_7)
                });
            }
            all_4
        });
        if world
            .is_true(&world.look_up("ruamel.yaml.tokens:SHOW_LINES").await?)
            .await?
        {
            let mut done_8 = block(async {
                world
                    .call(
                        &arguments,
                        "append",
                        Args::new([op(
                            world,
                            Op::Add,
                            &text("line: "),
                            &call(
                                world,
                                "builtins:str",
                                Args::new([world.get(&this, "start_mark.line").await?]),
                            )
                            .await?,
                        )
                        .await?]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_9) = &done_8 {
                let error_9 = error_9.clone();
                {
                    done_8 = block(async { Ok(Flow::Next) }).await;
                }
            }
            done_8?;
        }
        let mut done_10 = block(async {
            world
                .call(
                    &arguments,
                    "append",
                    Args::new([op(
                        world,
                        Op::Add,
                        &text("comment: "),
                        &call(
                            world,
                            "builtins:str",
                            Args::new([world.get(&this, "_comment").await?]),
                        )
                        .await?,
                    )
                    .await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_11) = &done_10 {
            let error_11 = error_11.clone();
            {
                done_10 = block(async { Ok(Flow::Next) }).await;
            }
        }
        done_10?;
        Ok({
            let mut shown_12 = String::new();
            shown_12 += &shown(
                world,
                &world.get(&this, "__class__.__name__").await?,
                ' ',
                "",
            )
            .await?;
            shown_12.push_str("(");
            shown_12 += &shown(
                world,
                &world
                    .call(&text(", "), "join", Args::new([arguments.clone()]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_12.push_str(")");
            Val::from(shown_12)
        })
    })
}

/// `ruamel.yaml.tokens:Token.column`
fn token_column(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.get(&this, "start_mark.column").await
    })
}

/// `ruamel.yaml.tokens:Token.column.setter`
fn token_column_setter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let pos = locals.take("pos");
        let new_1 = pos.clone();
        world
            .set(&world.get(&this, "start_mark").await?, "column", new_1)
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.tokens:Token.add_post_comment`
fn token_add_post_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let comment = locals.take("comment");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([this.clone(), text("_comment")]),
                )
                .await?,
            )
            .await?)
        {
            world
                .set(&this, "_comment", list(vec![Val::None, Val::None]))
                .await?;
        } else {
            if !(contains(
                world,
                &list(vec![Val::Int(2), Val::Int(5)]),
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&this, "_comment").await?]),
                )
                .await?,
            )
            .await?)
            {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
        }
        let new_1 = comment.clone();
        put_item(
            world,
            &world.get(&this, "_comment").await?,
            &Val::Int(0),
            new_1,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.tokens:Token.add_pre_comments`
fn token_add_pre_comments(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let comments = locals.take("comments");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([this.clone(), text("_comment")]),
                )
                .await?,
            )
            .await?)
        {
            world
                .set(&this, "_comment", list(vec![Val::None, Val::None]))
                .await?;
        } else {
            if !(equal(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&this, "_comment").await?]),
                )
                .await?,
                &Val::Int(2),
            )
            .await?)
            {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
        }
        if !(item(world, &world.get(&this, "_comment").await?, &Val::Int(1))
            .await?
            .is_none())
        {
            return Err(raised(
                world,
                &call(world, "builtins:AssertionError", Args::default()).await?,
            )
            .await);
        }
        let new_1 = comments.clone();
        put_item(
            world,
            &world.get(&this, "_comment").await?,
            &Val::Int(1),
            new_1,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.tokens:Token.add_comment_pre`
fn token_add_comment_pre(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let comment = locals.take("comment");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([this.clone(), text("_comment")]),
                )
                .await?,
            )
            .await?)
        {
            world
                .set(
                    &this,
                    "_comment",
                    list(vec![list(vec![]), Val::None, Val::None]),
                )
                .await?;
        } else {
            if !(equal(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&this, "_comment").await?]),
                )
                .await?,
                &Val::Int(3),
            )
            .await?)
            {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
            if item(world, &world.get(&this, "_comment").await?, &Val::Int(0))
                .await?
                .is_none()
            {
                let new_1 = list(vec![]);
                put_item(
                    world,
                    &world.get(&this, "_comment").await?,
                    &Val::Int(0),
                    new_1,
                )
                .await?;
            }
        }
        world
            .call(
                &item(world, &world.get(&this, "_comment").await?, &Val::Int(0)).await?,
                "append",
                Args::new([comment.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.tokens:Token.add_comment_eol`
fn token_add_comment_eol(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let comment = locals.take("comment");
        let comment_type = locals.take("comment_type");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([this.clone(), text("_comment")]),
                )
                .await?,
            )
            .await?)
        {
            world
                .set(
                    &this,
                    "_comment",
                    list(vec![Val::None, Val::None, Val::None]),
                )
                .await?;
        } else {
            if !(equal(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&this, "_comment").await?]),
                )
                .await?,
                &Val::Int(3),
            )
            .await?)
            {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
            if !(item(world, &world.get(&this, "_comment").await?, &Val::Int(1))
                .await?
                .is_none())
            {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
        }
        if item(world, &world.get(&this, "comment").await?, &Val::Int(1))
            .await?
            .is_none()
        {
            let new_1 = list(vec![]);
            put_item(
                world,
                &world.get(&this, "_comment").await?,
                &Val::Int(1),
                new_1,
            )
            .await?;
        }
        world
            .call(
                &item(world, &world.get(&this, "_comment").await?, &Val::Int(1)).await?,
                "extend",
                Args::new([op(
                    world,
                    Op::Mul,
                    &list(vec![Val::None]),
                    &op(
                        world,
                        Op::Sub,
                        &op(world, Op::Add, &comment_type, &Val::Int(1)).await?,
                        &call(
                            world,
                            "builtins:len",
                            Args::new([item(
                                world,
                                &world.get(&this, "comment").await?,
                                &Val::Int(1),
                            )
                            .await?]),
                        )
                        .await?,
                    )
                    .await?,
                )
                .await?]),
            )
            .await?;
        let new_2 = comment.clone();
        put_item(
            world,
            &item(world, &world.get(&this, "_comment").await?, &Val::Int(1)).await?,
            &comment_type,
            new_2,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.tokens:Token.add_comment_post`
fn token_add_comment_post(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let comment = locals.take("comment");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([this.clone(), text("_comment")]),
                )
                .await?,
            )
            .await?)
        {
            world
                .set(
                    &this,
                    "_comment",
                    list(vec![Val::None, Val::None, list(vec![])]),
                )
                .await?;
        } else {
            if !(equal(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&this, "_comment").await?]),
                )
                .await?,
                &Val::Int(3),
            )
            .await?)
            {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
            if item(world, &world.get(&this, "_comment").await?, &Val::Int(2))
                .await?
                .is_none()
            {
                let new_1 = list(vec![]);
                put_item(
                    world,
                    &world.get(&this, "_comment").await?,
                    &Val::Int(2),
                    new_1,
                )
                .await?;
            }
        }
        world
            .call(
                &item(world, &world.get(&this, "_comment").await?, &Val::Int(2)).await?,
                "append",
                Args::new([comment.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.tokens:Token.comment`
fn token_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:getattr",
            Args::new([this.clone(), text("_comment"), Val::None]),
        )
        .await
    })
}

/// `ruamel.yaml.tokens:Token.move_old_comment`
fn token_move_old_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let target = locals.take("target");
        let empty = locals.take("empty");
        let mut c = world.get(&this, "comment").await?;
        if c.is_none() {
            return Ok(Val::None);
        }
        if world
            .is_instance(
                &target,
                &Val::tuple([
                    world.look_up("ruamel.yaml.tokens:StreamEndToken").await?,
                    world
                        .look_up("ruamel.yaml.tokens:DocumentStartToken")
                        .await?,
                ]),
            )
            .await?
        {
            return Ok(Val::None);
        }
        call(
            world,
            "builtins:delattr",
            Args::new([this.clone(), text("_comment")]),
        )
        .await?;
        let tc = world.get(&target, "comment").await?;
        if !world.is_true(&tc).await? {
            if world.is_true(&empty).await? {
                c = list(vec![
                    item(world, &c, &Val::Int(0)).await?,
                    item(world, &c, &Val::Int(1)).await?,
                    Val::None,
                    Val::None,
                    item(world, &c, &Val::Int(0)).await?,
                ]);
            }
            world.set(&target, "_comment", c.clone()).await?;
            return Ok(this.clone());
        }
        if (world.is_true(&item(world, &c, &Val::Int(0)).await?).await?
            && world
                .is_true(&item(world, &tc, &Val::Int(0)).await?)
                .await?)
            || (world.is_true(&item(world, &c, &Val::Int(1)).await?).await?
                && world
                    .is_true(&item(world, &tc, &Val::Int(1)).await?)
                    .await?)
        {
            if world
                .is_instance(
                    &item(world, &c, &Val::Int(1)).await?,
                    &world.name("builtins:list")?,
                )
                .await?
                && world
                    .is_instance(
                        &item(world, &tc, &Val::Int(1)).await?,
                        &world.name("builtins:list")?,
                    )
                    .await?
            {
                world
                    .call(
                        &item(world, &c, &Val::Int(1)).await?,
                        "extend",
                        Args::new([item(world, &tc, &Val::Int(1)).await?]),
                    )
                    .await?;
            } else {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:NotImplementedError",
                        Args::new([{
                            let mut shown_1 = String::new();
                            shown_1.push_str("overlap in comment ");
                            shown_1 += &shown(world, &c, 'r', "").await?;
                            shown_1.push_str(" ");
                            shown_1 += &shown(world, &tc, 'r', "").await?;
                            Val::from(shown_1)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
        }
        if world.is_true(&item(world, &c, &Val::Int(0)).await?).await? {
            put_item(
                world,
                &tc,
                &Val::Int(0),
                item(world, &c, &Val::Int(0)).await?,
            )
            .await?;
        }
        if world.is_true(&item(world, &c, &Val::Int(1)).await?).await? {
            put_item(
                world,
                &tc,
                &Val::Int(1),
                item(world, &c, &Val::Int(1)).await?,
            )
            .await?;
        }
        Ok(this.clone())
    })
}

/// `ruamel.yaml.tokens:Token.split_old_comment`
fn token_split_old_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let comment = world.get(&this, "comment").await?;
        if comment.is_none() || (item(world, &comment, &Val::Int(0)).await?.is_none()) {
            return Ok(Val::None);
        }
        let ret_val = list(vec![item(world, &comment, &Val::Int(0)).await?, Val::None]);
        if item(world, &comment, &Val::Int(1)).await?.is_none() {
            call(
                world,
                "builtins:delattr",
                Args::new([this.clone(), text("_comment")]),
            )
            .await?;
        }
        Ok(ret_val.clone())
    })
}

/// `ruamel.yaml.tokens:Token.move_new_comment`
fn token_move_new_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let target = locals.take("target");
        let empty = locals.take("empty");
        let mut c = world.get(&this, "comment").await?;
        if c.is_none() {
            return Ok(Val::None);
        }
        if world
            .is_instance(
                &target,
                &Val::tuple([
                    world.look_up("ruamel.yaml.tokens:StreamEndToken").await?,
                    world
                        .look_up("ruamel.yaml.tokens:DocumentStartToken")
                        .await?,
                ]),
            )
            .await?
        {
            return Ok(Val::None);
        }
        call(
            world,
            "builtins:delattr",
            Args::new([this.clone(), text("_comment")]),
        )
        .await?;
        let tc = world.get(&target, "comment").await?;
        if !world.is_true(&tc).await? {
            if world.is_true(&empty).await? {
                c = list(vec![
                    item(world, &c, &Val::Int(0)).await?,
                    item(world, &c, &Val::Int(1)).await?,
                    item(world, &c, &Val::Int(2)).await?,
                ]);
            }
            world.set(&target, "_comment", c.clone()).await?;
            return Ok(this.clone());
        }
        let mut idx = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([Val::Int(3)])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            idx = thing_2;
            if (!item(world, &c, &idx).await?.is_none())
                && (!item(world, &tc, &idx).await?.is_none())
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:NotImplementedError",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3.push_str("overlap in comment ");
                            shown_3 += &shown(world, &c, 'r', "").await?;
                            shown_3.push_str(" ");
                            shown_3 += &shown(world, &tc, 'r', "").await?;
                            Val::from(shown_3)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
        }
        let mut each_4 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([Val::Int(3)])).await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            idx = thing_5;
            if world.is_true(&item(world, &c, &idx).await?).await? {
                put_item(world, &tc, &idx, item(world, &c, &idx).await?).await?;
            }
        }
        Ok(this.clone())
    })
}

/// `ruamel.yaml.tokens:DirectiveToken.__init__`
fn directive_token_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let value = locals.take("value");
        let start_mark = locals.take("start_mark");
        let end_mark = locals.take("end_mark");
        world
            .call(
                &world.look_up("ruamel.yaml.tokens:Token").await?,
                "__init__",
                Args::new([this.clone(), start_mark.clone(), end_mark.clone()]),
            )
            .await?;
        world.set(&this, "name", name.clone()).await?;
        world.set(&this, "value", value.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.tokens:StreamStartToken.__init__`
fn stream_start_token_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let start_mark = locals.take("start_mark");
        let end_mark = locals.take("end_mark");
        let encoding = locals.take("encoding");
        world
            .call(
                &world.look_up("ruamel.yaml.tokens:Token").await?,
                "__init__",
                Args::new([this.clone(), start_mark.clone(), end_mark.clone()]),
            )
            .await?;
        world.set(&this, "encoding", encoding.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.tokens:AliasToken.__init__`
fn alias_token_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let value = locals.take("value");
        let start_mark = locals.take("start_mark");
        let end_mark = locals.take("end_mark");
        world
            .call(
                &world.look_up("ruamel.yaml.tokens:Token").await?,
                "__init__",
                Args::new([this.clone(), start_mark.clone(), end_mark.clone()]),
            )
            .await?;
        world.set(&this, "value", value.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.tokens:AnchorToken.__init__`
fn anchor_token_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let value = locals.take("value");
        let start_mark = locals.take("start_mark");
        let end_mark = locals.take("end_mark");
        world
            .call(
                &world.look_up("ruamel.yaml.tokens:Token").await?,
                "__init__",
                Args::new([this.clone(), start_mark.clone(), end_mark.clone()]),
            )
            .await?;
        world.set(&this, "value", value.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.tokens:TagToken.__init__`
fn tag_token_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let value = locals.take("value");
        let start_mark = locals.take("start_mark");
        let end_mark = locals.take("end_mark");
        world
            .call(
                &world.look_up("ruamel.yaml.tokens:Token").await?,
                "__init__",
                Args::new([this.clone(), start_mark.clone(), end_mark.clone()]),
            )
            .await?;
        world.set(&this, "value", value.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.tokens:ScalarToken.__init__`
fn scalar_token_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let value = locals.take("value");
        let plain = locals.take("plain");
        let start_mark = locals.take("start_mark");
        let end_mark = locals.take("end_mark");
        let style = locals.take("style");
        world
            .call(
                &world.look_up("ruamel.yaml.tokens:Token").await?,
                "__init__",
                Args::new([this.clone(), start_mark.clone(), end_mark.clone()]),
            )
            .await?;
        world.set(&this, "value", value.clone()).await?;
        world.set(&this, "plain", plain.clone()).await?;
        world.set(&this, "style", style.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.tokens:CommentToken.__init__`
fn comment_token_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let value = locals.take("value");
        let start_mark = locals.take("start_mark");
        let end_mark = locals.take("end_mark");
        let column = locals.take("column");
        if start_mark.is_none() {
            if !!column.is_none() {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
            world.set(&this, "_column", column.clone()).await?;
        }
        world
            .call(
                &world.look_up("ruamel.yaml.tokens:Token").await?,
                "__init__",
                Args::new([this.clone(), start_mark.clone(), end_mark.clone()]),
            )
            .await?;
        world.set(&this, "_value", value.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.tokens:CommentToken.value`
fn comment_token_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_instance(
                &world.get(&this, "_value").await?,
                &world.name("builtins:str")?,
            )
            .await?
        {
            return world.get(&this, "_value").await;
        }
        world
            .call(
                &text(""),
                "join",
                Args::new([world.get(&this, "_value").await?]),
            )
            .await
    })
}

/// `ruamel.yaml.tokens:CommentToken.value.setter`
fn comment_token_value_setter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let val = locals.take("val");
        world.set(&this, "_value", val.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.tokens:CommentToken.reset`
fn comment_token_reset(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([this.clone(), text("pre_done")]),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "builtins:delattr",
                Args::new([this.clone(), text("pre_done")]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.tokens:CommentToken.__repr__`
fn comment_token_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut v = {
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &world.get(&this, "value").await?, 'r', "").await?;
            Val::from(shown_1)
        };
        if world
            .is_true(&world.look_up("ruamel.yaml.tokens:SHOW_LINES").await?)
            .await?
        {
            let mut done_2 = block(async {
                v = change(
                    world,
                    Op::Add,
                    &v,
                    &op(
                        world,
                        Op::Add,
                        &text(", line: "),
                        &call(
                            world,
                            "builtins:str",
                            Args::new([world.get(&this, "start_mark.line").await?]),
                        )
                        .await?,
                    )
                    .await?,
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_3) = &done_2 {
                let error_3 = error_3.clone();
                {
                    done_2 = block(async { Ok(Flow::Next) }).await;
                }
            }
            done_2?;
            let mut done_4 = block(async {
                v = change(
                    world,
                    Op::Add,
                    &v,
                    &op(
                        world,
                        Op::Add,
                        &text(", col: "),
                        &call(
                            world,
                            "builtins:str",
                            Args::new([world.get(&this, "start_mark.column").await?]),
                        )
                        .await?,
                    )
                    .await?,
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_4 {
                let error_5 = error_5.clone();
                {
                    done_4 = block(async { Ok(Flow::Next) }).await;
                }
            }
            done_4?;
        }
        Ok({
            let mut shown_6 = String::new();
            shown_6.push_str("CommentToken(");
            shown_6 += &shown(world, &v, ' ', "").await?;
            shown_6.push_str(")");
            Val::from(shown_6)
        })
    })
}

/// `ruamel.yaml.tokens:CommentToken.__eq__`
fn comment_token_eq(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let other = locals.take("other");
        if !equal(
            world,
            &world.get(&this, "start_mark").await?,
            &world.get(&other, "start_mark").await?,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        if !equal(
            world,
            &world.get(&this, "end_mark").await?,
            &world.get(&other, "end_mark").await?,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        if !equal(
            world,
            &world.get(&this, "value").await?,
            &world.get(&other, "value").await?,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(true))
    })
}

/// `ruamel.yaml.tokens:CommentToken.__ne__`
fn comment_token_ne(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let other = locals.take("other");
        Ok(Val::Bool(
            !(world
                .is_true(
                    &world
                        .call(&this, "__eq__", Args::new([other.clone()]))
                        .await?,
                )
                .await?),
        ))
    })
}

pub(super) static NAMES: Names = &[
    code!("ruamel.yaml.tokens:Token.__init__", token_init),
    code!("ruamel.yaml.tokens:Token.__repr__", token_repr),
    code!("ruamel.yaml.tokens:Token.column", token_column),
    code!(
        "ruamel.yaml.tokens:Token.column.setter",
        token_column_setter
    ),
    code!(
        "ruamel.yaml.tokens:Token.add_post_comment",
        token_add_post_comment
    ),
    code!(
        "ruamel.yaml.tokens:Token.add_pre_comments",
        token_add_pre_comments
    ),
    code!(
        "ruamel.yaml.tokens:Token.add_comment_pre",
        token_add_comment_pre
    ),
    code!(
        "ruamel.yaml.tokens:Token.add_comment_eol",
        token_add_comment_eol
    ),
    code!(
        "ruamel.yaml.tokens:Token.add_comment_post",
        token_add_comment_post
    ),
    code!("ruamel.yaml.tokens:Token.comment", token_comment),
    code!(
        "ruamel.yaml.tokens:Token.move_old_comment",
        token_move_old_comment
    ),
    code!(
        "ruamel.yaml.tokens:Token.split_old_comment",
        token_split_old_comment
    ),
    code!(
        "ruamel.yaml.tokens:Token.move_new_comment",
        token_move_new_comment
    ),
    code!(
        "ruamel.yaml.tokens:DirectiveToken.__init__",
        directive_token_init
    ),
    code!(
        "ruamel.yaml.tokens:StreamStartToken.__init__",
        stream_start_token_init
    ),
    code!("ruamel.yaml.tokens:AliasToken.__init__", alias_token_init),
    code!("ruamel.yaml.tokens:AnchorToken.__init__", anchor_token_init),
    code!("ruamel.yaml.tokens:TagToken.__init__", tag_token_init),
    code!("ruamel.yaml.tokens:ScalarToken.__init__", scalar_token_init),
    code!(
        "ruamel.yaml.tokens:CommentToken.__init__",
        comment_token_init
    ),
    code!("ruamel.yaml.tokens:CommentToken.value", comment_token_value),
    code!(
        "ruamel.yaml.tokens:CommentToken.value.setter",
        comment_token_value_setter
    ),
    code!("ruamel.yaml.tokens:CommentToken.reset", comment_token_reset),
    code!(
        "ruamel.yaml.tokens:CommentToken.__repr__",
        comment_token_repr
    ),
    code!("ruamel.yaml.tokens:CommentToken.__eq__", comment_token_eq),
    code!("ruamel.yaml.tokens:CommentToken.__ne__", comment_token_ne),
];
