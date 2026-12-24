//! `ruamel.yaml.comments` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `ruamel.yaml.comments:IDX.__init__`
fn idx_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.set(&this, "_idx", Val::Int(0)).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:IDX.__call__`
fn idx_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let x = world.get(&this, "_idx").await?;
        let own_1 = this.clone();
        let new = change(
            world,
            Op::Add,
            &world.get(&own_1, "_idx").await?,
            &Val::Int(1),
        )
        .await?;
        world.set(&own_1, "_idx", new).await?;
        Ok(x.clone())
    })
}

/// `ruamel.yaml.comments:IDX.__str__`
fn idx_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:str",
            Args::new([world.get(&this, "_idx").await?]),
        )
        .await
    })
}

/// `ruamel.yaml.comments:Comment.__init__`
fn comment_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let old = locals.take("old");
        world
            .set(
                &this,
                "_pre",
                if world.is_true(&old).await? {
                    Val::None
                } else {
                    list(vec![])
                },
            )
            .await?;
        world.set(&this, "comment", Val::None).await?;
        world
            .set(&this, "_items", NewDict::default().done())
            .await?;
        world.set(&this, "_post", list(vec![])).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:Comment.__str__`
fn comment_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut end = Val::None;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:bool",
                    Args::new([world.get(&this, "_post").await?]),
                )
                .await?,
            )
            .await?
        {
            end = op(
                world,
                Op::Add,
                &text(",\n  end="),
                &call(
                    world,
                    "builtins:str",
                    Args::new([world.get(&this, "_post").await?]),
                )
                .await?,
            )
            .await?;
        } else {
            end = text("");
        }
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("Comment(comment=");
            shown_1 += &shown(world, &world.get(&this, "comment").await?, ' ', "").await?;
            shown_1.push_str(",\n  items=");
            shown_1 += &shown(world, &world.get(&this, "_items").await?, ' ', "").await?;
            shown_1 += &shown(world, &end, ' ', "").await?;
            shown_1.push_str(")");
            Val::from(shown_1)
        })
    })
}

/// `ruamel.yaml.comments:Comment._old__repr__`
fn comment_old_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut end = Val::None;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:bool",
                    Args::new([world.get(&this, "_post").await?]),
                )
                .await?,
            )
            .await?
        {
            end = op(
                world,
                Op::Add,
                &text(",\n  end="),
                &call(
                    world,
                    "builtins:str",
                    Args::new([world.get(&this, "_post").await?]),
                )
                .await?,
            )
            .await?;
        } else {
            end = text("");
        }
        let mut ln = Val::None;
        let mut done_1 = block(async {
            ln = op(
                world,
                Op::Add,
                &call(
                    world,
                    "builtins:max",
                    Args::new([list({
                        let mut all_2 = Vec::new();
                        let mut each_3 =
                            Each::of(world, &world.get(&this, "_items").await?).await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let k = thing_4;
                            all_2.push(
                                call(
                                    world,
                                    "builtins:len",
                                    Args::new([call(
                                        world,
                                        "builtins:str",
                                        Args::new([k.clone()]),
                                    )
                                    .await?]),
                                )
                                .await?,
                            );
                        }
                        all_2
                    })]),
                )
                .await?,
                &Val::Int(1),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    ln = text("");
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        let mut it = world
            .call(
                &text("    "),
                "join",
                Args::new([list({
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(
                        world,
                        &world
                            .call(&world.get(&this, "_items").await?, "items", Args::default())
                            .await?,
                    )
                    .await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let [part_9, part_10] = unpack(world, &thing_8).await?;
                        let k = part_9;
                        let v = part_10;
                        all_6.push({
                            let mut shown_11 = String::new();
                            shown_11 += &shown(
                                world,
                                &op(
                                    world,
                                    Op::Add,
                                    &call(world, "builtins:str", Args::new([k.clone()])).await?,
                                    &text(":"),
                                )
                                .await?,
                                ' ',
                                &{
                                    let mut shown_12 = String::new();
                                    shown_12 += &shown(world, &ln, ' ', "").await?;
                                    Val::from(shown_12)
                                }
                                .to_text(),
                            )
                            .await?;
                            shown_11.push_str(" ");
                            shown_11 += &shown(world, &v, ' ', "").await?;
                            shown_11.push_str("\n");
                            Val::from(shown_11)
                        });
                    }
                    all_6
                })]),
            )
            .await?;
        if world.is_true(&it).await? {
            it = op(
                world,
                Op::Add,
                &op(world, Op::Add, &text("\n    "), &it).await?,
                &text("  "),
            )
            .await?;
        }
        Ok({
            let mut shown_13 = String::new();
            shown_13.push_str("Comment(\n  start=");
            shown_13 += &shown(world, &world.get(&this, "comment").await?, ' ', "").await?;
            shown_13.push_str(",\n  items={");
            shown_13 += &shown(world, &it, ' ', "").await?;
            shown_13.push_str("}");
            shown_13 += &shown(world, &end, ' ', "").await?;
            shown_13.push_str(")");
            Val::from(shown_13)
        })
    })
}

/// `ruamel.yaml.comments:Comment.__repr__`
fn comment_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.get(&this, "_pre").await?.is_none() {
            return world.call(&this, "_old__repr__", Args::default()).await;
        }
        let mut end = Val::None;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:bool",
                    Args::new([world.get(&this, "_post").await?]),
                )
                .await?,
            )
            .await?
        {
            end = op(
                world,
                Op::Add,
                &text(",\n  end="),
                &call(
                    world,
                    "builtins:repr",
                    Args::new([world.get(&this, "_post").await?]),
                )
                .await?,
            )
            .await?;
        } else {
            end = text("");
        }
        let mut ln = Val::None;
        let mut done_1 = block(async {
            ln = op(
                world,
                Op::Add,
                &call(
                    world,
                    "builtins:max",
                    Args::new([list({
                        let mut all_2 = Vec::new();
                        let mut each_3 =
                            Each::of(world, &world.get(&this, "_items").await?).await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let k = thing_4;
                            all_2.push(
                                call(
                                    world,
                                    "builtins:len",
                                    Args::new([call(
                                        world,
                                        "builtins:str",
                                        Args::new([k.clone()]),
                                    )
                                    .await?]),
                                )
                                .await?,
                            );
                        }
                        all_2
                    })]),
                )
                .await?,
                &Val::Int(1),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    ln = text("");
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        let mut it = world
            .call(
                &text("    "),
                "join",
                Args::new([list({
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(
                        world,
                        &world
                            .call(&world.get(&this, "_items").await?, "items", Args::default())
                            .await?,
                    )
                    .await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let [part_9, part_10] = unpack(world, &thing_8).await?;
                        let k = part_9;
                        let v = part_10;
                        all_6.push({
                            let mut shown_11 = String::new();
                            shown_11 += &shown(
                                world,
                                &op(
                                    world,
                                    Op::Add,
                                    &call(world, "builtins:str", Args::new([k.clone()])).await?,
                                    &text(":"),
                                )
                                .await?,
                                ' ',
                                &{
                                    let mut shown_12 = String::new();
                                    shown_12 += &shown(world, &ln, ' ', "").await?;
                                    Val::from(shown_12)
                                }
                                .to_text(),
                            )
                            .await?;
                            shown_11.push_str(" ");
                            shown_11 += &shown(world, &v, ' ', "").await?;
                            shown_11.push_str("\n");
                            Val::from(shown_11)
                        });
                    }
                    all_6
                })]),
            )
            .await?;
        if world.is_true(&it).await? {
            it = op(
                world,
                Op::Add,
                &op(world, Op::Add, &text("\n    "), &it).await?,
                &text("  "),
            )
            .await?;
        }
        Ok({
            let mut shown_13 = String::new();
            shown_13.push_str("Comment(\n  pre=");
            shown_13 += &shown(world, &world.get(&this, "pre").await?, ' ', "").await?;
            shown_13.push_str(",\n  items={");
            shown_13 += &shown(world, &it, ' ', "").await?;
            shown_13.push_str("}");
            shown_13 += &shown(world, &end, ' ', "").await?;
            shown_13.push_str(")");
            Val::from(shown_13)
        })
    })
}

/// `ruamel.yaml.comments:Comment.items`
fn comment_items(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.get(&this, "_items").await
    })
}

/// `ruamel.yaml.comments:Comment.end`
fn comment_end(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.get(&this, "_post").await
    })
}

/// `ruamel.yaml.comments:Comment.end.setter`
fn comment_end_setter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let value = locals.take("value");
        world.set(&this, "_post", value.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:Comment.pre`
fn comment_pre(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.get(&this, "_pre").await
    })
}

/// `ruamel.yaml.comments:Comment.pre.setter`
fn comment_pre_setter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let value = locals.take("value");
        world.set(&this, "_pre", value.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:Comment.get`
fn comment_get(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let item_ = locals.take("item");
        let pos = locals.take("pos");
        let x = world
            .call(
                &world.get(&this, "_items").await?,
                "get",
                Args::new([item_.clone()]),
            )
            .await?;
        if x.is_none()
            || (ordered(
                world,
                &call(world, "builtins:len", Args::new([x.clone()])).await?,
                &pos,
                std::cmp::Ordering::is_lt,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        item(world, &x, &pos).await
    })
}

/// `ruamel.yaml.comments:Comment.set`
fn comment_set(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let item_ = locals.take("item");
        let pos = locals.take("pos");
        let value = locals.take("value");
        let mut x = world
            .call(
                &world.get(&this, "_items").await?,
                "get",
                Args::new([item_.clone()]),
            )
            .await?;
        if x.is_none() {
            let value_1 = op(
                world,
                Op::Mul,
                &list(vec![Val::None]),
                &op(world, Op::Add, &pos, &Val::Int(1)).await?,
            )
            .await?;
            let new_2 = value_1.clone();
            put_item(world, &world.get(&this, "_items").await?, &item_, new_2).await?;
            x = value_1.clone();
        } else {
            while ordered(
                world,
                &call(world, "builtins:len", Args::new([x.clone()])).await?,
                &pos,
                std::cmp::Ordering::is_le,
            )
            .await?
            {
                world.call(&x, "append", Args::new([Val::None])).await?;
            }
        }
        if !(item(world, &x, &pos).await?.is_none()) {
            return Err(raised(
                world,
                &call(world, "builtins:AssertionError", Args::default()).await?,
            )
            .await);
        }
        put_item(world, &x, &pos, value.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:Comment.__contains__`
fn comment_contains(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let x = locals.take("x");
        let mut c = Val::None;
        if world.is_true(&world.get(&this, "comment").await?).await? {
            if world
                .is_true(&item(world, &world.get(&this, "comment").await?, &Val::Int(0)).await?)
                .await?
                && (contains(
                    world,
                    &world
                        .get(
                            &item(world, &world.get(&this, "comment").await?, &Val::Int(0)).await?,
                            "value",
                        )
                        .await?,
                    &x,
                )
                .await?)
            {
                return Ok(Val::Bool(true));
            }
            if world
                .is_true(&item(world, &world.get(&this, "comment").await?, &Val::Int(1)).await?)
                .await?
            {
                let mut each_1 = Each::of(
                    world,
                    &item(world, &world.get(&this, "comment").await?, &Val::Int(1)).await?,
                )
                .await?;
                while let Some(thing_2) = each_1.next(world).await? {
                    c = thing_2;
                    if contains(world, &world.get(&c, "value").await?, &x).await? {
                        return Ok(Val::Bool(true));
                    }
                }
            }
        }
        let mut each_3 = Each::of(
            world,
            &world
                .call(&world.get(&this, "items").await?, "values", Args::default())
                .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let value = thing_4;
            if !world.is_true(&value).await? {
                continue;
            }
            let mut each_5 = Each::of(world, &value).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                c = thing_6;
                if world.is_true(&c).await?
                    && (contains(world, &world.get(&c, "value").await?, &x).await?)
                {
                    return Ok(Val::Bool(true));
                }
            }
        }
        if world.is_true(&world.get(&this, "end").await?).await? {
            let mut each_7 = Each::of(world, &world.get(&this, "end").await?).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                c = thing_8;
                if contains(world, &world.get(&c, "value").await?, &x).await? {
                    return Ok(Val::Bool(true));
                }
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `ruamel.yaml.comments:Format.__init__`
fn format_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.set(&this, "_flow_style", Val::None).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:Format.set_flow_style`
fn format_set_flow_style(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.set(&this, "_flow_style", Val::Bool(true)).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:Format.set_block_style`
fn format_set_block_style(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.set(&this, "_flow_style", Val::Bool(false)).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:Format.flow_style`
fn format_flow_style(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let default = locals.take("default");
        if world.get(&this, "_flow_style").await?.is_none() {
            return Ok(default.clone());
        }
        world.get(&this, "_flow_style").await
    })
}

/// `ruamel.yaml.comments:Format.__repr__`
fn format_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("Format(");
            shown_1 += &shown(world, &world.get(&this, "_flow_style").await?, ' ', "").await?;
            shown_1.push_str(")");
            Val::from(shown_1)
        })
    })
}

/// `ruamel.yaml.comments:LineCol.__init__`
fn line_col_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.set(&this, "line", Val::None).await?;
        world.set(&this, "col", Val::None).await?;
        world.set(&this, "data", Val::None).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:LineCol.add_kv_line_col`
fn line_col_add_kv_line_col(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let data = locals.take("data");
        if world.get(&this, "data").await?.is_none() {
            world.set(&this, "data", NewDict::default().done()).await?;
        }
        let new_1 = data.clone();
        put_item(world, &world.get(&this, "data").await?, &key, new_1).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:LineCol.key`
fn line_col_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let k = locals.take("k");
        world
            .call(
                &this,
                "_kv",
                Args::new([k.clone(), Val::Int(0), Val::Int(1)]),
            )
            .await
    })
}

/// `ruamel.yaml.comments:LineCol.value`
fn line_col_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let k = locals.take("k");
        world
            .call(
                &this,
                "_kv",
                Args::new([k.clone(), Val::Int(2), Val::Int(3)]),
            )
            .await
    })
}

/// `ruamel.yaml.comments:LineCol._kv`
fn line_col_kv(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let k = locals.take("k");
        let x0 = locals.take("x0");
        let x1 = locals.take("x1");
        if world.get(&this, "data").await?.is_none() {
            return Ok(Val::None);
        }
        let data = item(world, &world.get(&this, "data").await?, &k).await?;
        Ok(Val::tuple([
            item(world, &data, &x0).await?,
            item(world, &data, &x1).await?,
        ]))
    })
}

/// `ruamel.yaml.comments:LineCol.item`
fn line_col_item(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let idx = locals.take("idx");
        if world.get(&this, "data").await?.is_none() {
            return Ok(Val::None);
        }
        Ok(Val::tuple([
            item(
                world,
                &item(world, &world.get(&this, "data").await?, &idx).await?,
                &Val::Int(0),
            )
            .await?,
            item(
                world,
                &item(world, &world.get(&this, "data").await?, &idx).await?,
                &Val::Int(1),
            )
            .await?,
        ]))
    })
}

/// `ruamel.yaml.comments:LineCol.add_idx_line_col`
fn line_col_add_idx_line_col(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let data = locals.take("data");
        if world.get(&this, "data").await?.is_none() {
            world.set(&this, "data", NewDict::default().done()).await?;
        }
        let new_1 = data.clone();
        put_item(world, &world.get(&this, "data").await?, &key, new_1).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:LineCol.__repr__`
fn line_col_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("LineCol(");
            shown_1 += &shown(world, &world.get(&this, "line").await?, ' ', "").await?;
            shown_1.push_str(", ");
            shown_1 += &shown(world, &world.get(&this, "col").await?, ' ', "").await?;
            shown_1.push_str(")");
            Val::from(shown_1)
        })
    })
}

/// `ruamel.yaml.comments:CommentedBase.ca`
fn commented_base_ca(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([
                        this.clone(),
                        world
                            .get(
                                &world.look_up("ruamel.yaml.comments:Comment").await?,
                                "attrib",
                            )
                            .await?,
                    ]),
                )
                .await?,
            )
            .await?)
        {
            call(
                world,
                "builtins:setattr",
                Args::new([
                    this.clone(),
                    world
                        .get(
                            &world.look_up("ruamel.yaml.comments:Comment").await?,
                            "attrib",
                        )
                        .await?,
                    call(world, "ruamel.yaml.comments:Comment", Args::default()).await?,
                ]),
            )
            .await?;
        }
        call(
            world,
            "builtins:getattr",
            Args::new([
                this.clone(),
                world
                    .get(
                        &world.look_up("ruamel.yaml.comments:Comment").await?,
                        "attrib",
                    )
                    .await?,
            ]),
        )
        .await
    })
}

/// `ruamel.yaml.comments:CommentedBase.yaml_end_comment_extend`
fn commented_base_yaml_end_comment_extend(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let comment = locals.take("comment");
        let clear = locals.take("clear");
        if comment.is_none() {
            return Ok(Val::None);
        }
        if world.is_true(&clear).await? || (world.get(&this, "ca.end").await?.is_none()) {
            let new_1 = list(vec![]);
            world
                .set(&world.get(&this, "ca").await?, "end", new_1)
                .await?;
        }
        world
            .call(
                &world.get(&this, "ca.end").await?,
                "extend",
                Args::new([comment.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedBase.yaml_key_comment_extend`
fn commented_base_yaml_key_comment_extend(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let comment = locals.take("comment");
        let clear = locals.take("clear");
        let r = world
            .call(
                &world.get(&this, "ca._items").await?,
                "setdefault",
                Args::new([
                    key.clone(),
                    list(vec![Val::None, Val::None, Val::None, Val::None]),
                ]),
            )
            .await?;
        if world.is_true(&clear).await? || (item(world, &r, &Val::Int(1)).await?.is_none()) {
            if !item(world, &comment, &Val::Int(1)).await?.is_none() {
                if !(world
                    .is_instance(
                        &item(world, &comment, &Val::Int(1)).await?,
                        &world.name("builtins:list")?,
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
            put_item(
                world,
                &r,
                &Val::Int(1),
                item(world, &comment, &Val::Int(1)).await?,
            )
            .await?;
        } else {
            world
                .call(
                    &item(world, &r, &Val::Int(1)).await?,
                    "extend",
                    Args::new([item(world, &comment, &Val::Int(0)).await?]),
                )
                .await?;
        }
        put_item(
            world,
            &r,
            &Val::Int(0),
            item(world, &comment, &Val::Int(0)).await?,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedBase.yaml_value_comment_extend`
fn commented_base_yaml_value_comment_extend(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let comment = locals.take("comment");
        let clear = locals.take("clear");
        let r = world
            .call(
                &world.get(&this, "ca._items").await?,
                "setdefault",
                Args::new([
                    key.clone(),
                    list(vec![Val::None, Val::None, Val::None, Val::None]),
                ]),
            )
            .await?;
        if world.is_true(&clear).await? || (item(world, &r, &Val::Int(3)).await?.is_none()) {
            if !item(world, &comment, &Val::Int(1)).await?.is_none() {
                if !(world
                    .is_instance(
                        &item(world, &comment, &Val::Int(1)).await?,
                        &world.name("builtins:list")?,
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
            put_item(
                world,
                &r,
                &Val::Int(3),
                item(world, &comment, &Val::Int(1)).await?,
            )
            .await?;
        } else {
            world
                .call(
                    &item(world, &r, &Val::Int(3)).await?,
                    "extend",
                    Args::new([item(world, &comment, &Val::Int(0)).await?]),
                )
                .await?;
        }
        put_item(
            world,
            &r,
            &Val::Int(2),
            item(world, &comment, &Val::Int(0)).await?,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedBase.yaml_set_start_comment`
fn commented_base_yaml_set_start_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut comment = locals.take("comment");
        let indent = locals.take("indent");
        let commentmark = world.look_up("ruamel.yaml.error:CommentMark").await?;
        let commenttoken = world.look_up("ruamel.yaml.tokens:CommentToken").await?;
        let pre_comments = world
            .call(&this, "_yaml_clear_pre_comment", Args::default())
            .await?;
        if equal(
            world,
            &item(world, &comment, &Val::Int(-1)).await?,
            &text("\n"),
        )
        .await?
        {
            comment = item(
                world,
                &comment,
                &slice(world, Val::None, Val::Int(-1), Val::None).await?,
            )
            .await?;
        }
        let start_mark = world
            .call(&commentmark, "__call__", Args::new([indent.clone()]))
            .await?;
        let mut each_1 = Each::of(
            world,
            &world
                .call(&comment, "split", Args::new([text("\n")]))
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let mut com = thing_2;
            let c = world.call(&com, "strip", Args::default()).await?;
            if (ordered(
                world,
                &call(world, "builtins:len", Args::new([c.clone()])).await?,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?)
                && (!equal(world, &item(world, &c, &Val::Int(0)).await?, &text("#")).await?)
            {
                com = op(world, Op::Add, &text("# "), &com).await?;
            }
            world
                .call(
                    &pre_comments,
                    "append",
                    Args::new([world
                        .call(
                            &commenttoken,
                            "__call__",
                            Args::new([
                                op(world, Op::Add, &com, &text("\n")).await?,
                                start_mark.clone(),
                            ]),
                        )
                        .await?]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedBase.yaml_set_comment_before_after_key`
fn commented_base_yaml_set_comment_before_after_key(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let mut before = locals.take("before");
        let indent = locals.take("indent");
        let mut after = locals.take("after");
        let mut after_indent = locals.take("after_indent");
        let commentmark = world.look_up("ruamel.yaml.error:CommentMark").await?;
        let commenttoken = Shared::of(world.look_up("ruamel.yaml.tokens:CommentToken").await?);
        let comment_token = world.closure("ruamel.yaml.comments:CommentedBase.yaml_set_comment_before_after_key.<locals>.comment_token", &[], commented_base_yaml_set_comment_before_after_key_comment_token, vec![Param { name: "s", kind: "", default: None }, Param { name: "mark", kind: "", default: None }], &[("CommentToken", &commenttoken)]);
        if after_indent.is_none() {
            after_indent = op(world, Op::Add, &indent, &Val::Int(2)).await?;
        }
        if world.is_true(&before).await?
            && (ordered(
                world,
                &call(world, "builtins:len", Args::new([before.clone()])).await?,
                &Val::Int(1),
                std::cmp::Ordering::is_gt,
            )
            .await?)
            && (equal(
                world,
                &item(world, &before, &Val::Int(-1)).await?,
                &text("\n"),
            )
            .await?)
        {
            before = item(
                world,
                &before,
                &slice(world, Val::None, Val::Int(-1), Val::None).await?,
            )
            .await?;
        }
        if world.is_true(&after).await?
            && (equal(
                world,
                &item(world, &after, &Val::Int(-1)).await?,
                &text("\n"),
            )
            .await?)
        {
            after = item(
                world,
                &after,
                &slice(world, Val::None, Val::Int(-1), Val::None).await?,
            )
            .await?;
        }
        let mut start_mark = world
            .call(&commentmark, "__call__", Args::new([indent.clone()]))
            .await?;
        let c = world
            .call(
                &world.get(&this, "ca.items").await?,
                "setdefault",
                Args::new([
                    key.clone(),
                    list(vec![Val::None, list(vec![]), Val::None, Val::None]),
                ]),
            )
            .await?;
        let mut com = Val::None;
        if !before.is_none() {
            if item(world, &c, &Val::Int(1)).await?.is_none() {
                put_item(world, &c, &Val::Int(1), list(vec![])).await?;
            }
            if equal(world, &before, &text("\n")).await? {
                world
                    .call(
                        &item(world, &c, &Val::Int(1)).await?,
                        "append",
                        Args::new([world
                            .call(
                                &comment_token,
                                "__call__",
                                Args::new([text(""), start_mark.clone()]),
                            )
                            .await?]),
                    )
                    .await?;
            } else {
                let mut each_1 = Each::of(
                    world,
                    &world
                        .call(&before, "split", Args::new([text("\n")]))
                        .await?,
                )
                .await?;
                while let Some(thing_2) = each_1.next(world).await? {
                    com = thing_2;
                    world
                        .call(
                            &item(world, &c, &Val::Int(1)).await?,
                            "append",
                            Args::new([world
                                .call(
                                    &comment_token,
                                    "__call__",
                                    Args::new([com.clone(), start_mark.clone()]),
                                )
                                .await?]),
                        )
                        .await?;
                }
            }
        }
        if world.is_true(&after).await? {
            start_mark = world
                .call(&commentmark, "__call__", Args::new([after_indent.clone()]))
                .await?;
            if item(world, &c, &Val::Int(3)).await?.is_none() {
                put_item(world, &c, &Val::Int(3), list(vec![])).await?;
            }
            let mut each_3 = Each::of(
                world,
                &world.call(&after, "split", Args::new([text("\n")])).await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                com = thing_4;
                world
                    .call(
                        &item(world, &c, &Val::Int(3)).await?,
                        "append",
                        Args::new([world
                            .call(
                                &comment_token,
                                "__call__",
                                Args::new([com.clone(), start_mark.clone()]),
                            )
                            .await?]),
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedBase.yaml_set_comment_before_after_key.<locals>.comment_token`
fn commented_base_yaml_set_comment_before_after_key_comment_token(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        let mark = locals.take("mark");
        let commenttoken = locals.shared("CommentToken");
        world
            .call(
                &commenttoken.get(),
                "__call__",
                Args::new([
                    op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Add,
                            &if world.is_true(&s).await? {
                                text("# ")
                            } else {
                                text("")
                            },
                            &s,
                        )
                        .await?,
                        &text("\n"),
                    )
                    .await?,
                    mark.clone(),
                ]),
            )
            .await
    })
}

/// `ruamel.yaml.comments:CommentedBase.fa`
fn commented_base_fa(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([
                        this.clone(),
                        world
                            .get(
                                &world.look_up("ruamel.yaml.comments:Format").await?,
                                "attrib",
                            )
                            .await?,
                    ]),
                )
                .await?,
            )
            .await?)
        {
            call(
                world,
                "builtins:setattr",
                Args::new([
                    this.clone(),
                    world
                        .get(
                            &world.look_up("ruamel.yaml.comments:Format").await?,
                            "attrib",
                        )
                        .await?,
                    call(world, "ruamel.yaml.comments:Format", Args::default()).await?,
                ]),
            )
            .await?;
        }
        call(
            world,
            "builtins:getattr",
            Args::new([
                this.clone(),
                world
                    .get(
                        &world.look_up("ruamel.yaml.comments:Format").await?,
                        "attrib",
                    )
                    .await?,
            ]),
        )
        .await
    })
}

/// `ruamel.yaml.comments:CommentedBase.yaml_add_eol_comment`
fn commented_base_yaml_add_eol_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut comment = locals.take("comment");
        let key = locals.take("key");
        let mut column = locals.take("column");
        let commenttoken = world.look_up("ruamel.yaml.tokens:CommentToken").await?;
        let commentmark = world.look_up("ruamel.yaml.error:CommentMark").await?;
        if column.is_none() {
            let mut done_1 = block(async {
                column = world
                    .call(&this, "_yaml_get_column", Args::new([key.clone()]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                    done_1 = block(async {
                        column = Val::Int(0);
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_1?;
        }
        if !equal(
            world,
            &item(world, &comment, &Val::Int(0)).await?,
            &text("#"),
        )
        .await?
        {
            comment = op(world, Op::Add, &text("# "), &comment).await?;
        }
        if column.is_none() {
            if equal(
                world,
                &item(world, &comment, &Val::Int(0)).await?,
                &text("#"),
            )
            .await?
            {
                comment = op(world, Op::Add, &text(" "), &comment).await?;
                column = Val::Int(0);
            }
        }
        let start_mark = world
            .call(&commentmark, "__call__", Args::new([column.clone()]))
            .await?;
        let ct = list(vec![
            world
                .call(
                    &commenttoken,
                    "__call__",
                    Args::new([comment.clone(), start_mark.clone()]),
                )
                .await?,
            Val::None,
        ]);
        world
            .call(
                &this,
                "_yaml_add_eol_comment",
                Args::new([ct.clone()]).with("key", key.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedBase.lc`
fn commented_base_lc(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([
                        this.clone(),
                        world
                            .get(
                                &world.look_up("ruamel.yaml.comments:LineCol").await?,
                                "attrib",
                            )
                            .await?,
                    ]),
                )
                .await?,
            )
            .await?)
        {
            call(
                world,
                "builtins:setattr",
                Args::new([
                    this.clone(),
                    world
                        .get(
                            &world.look_up("ruamel.yaml.comments:LineCol").await?,
                            "attrib",
                        )
                        .await?,
                    call(world, "ruamel.yaml.comments:LineCol", Args::default()).await?,
                ]),
            )
            .await?;
        }
        call(
            world,
            "builtins:getattr",
            Args::new([
                this.clone(),
                world
                    .get(
                        &world.look_up("ruamel.yaml.comments:LineCol").await?,
                        "attrib",
                    )
                    .await?,
            ]),
        )
        .await
    })
}

/// `ruamel.yaml.comments:CommentedBase._yaml_set_line_col`
fn commented_base_yaml_set_line_col(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let line = locals.take("line");
        let col = locals.take("col");
        let new_1 = line.clone();
        world
            .set(&world.get(&this, "lc").await?, "line", new_1)
            .await?;
        let new_2 = col.clone();
        world
            .set(&world.get(&this, "lc").await?, "col", new_2)
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedBase._yaml_set_kv_line_col`
fn commented_base_yaml_set_kv_line_col(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let data = locals.take("data");
        world
            .call(
                &world.get(&this, "lc").await?,
                "add_kv_line_col",
                Args::new([key.clone(), data.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedBase._yaml_set_idx_line_col`
fn commented_base_yaml_set_idx_line_col(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let data = locals.take("data");
        world
            .call(
                &world.get(&this, "lc").await?,
                "add_idx_line_col",
                Args::new([key.clone(), data.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedBase.anchor`
fn commented_base_anchor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([
                        this.clone(),
                        world
                            .get(
                                &world.look_up("ruamel.yaml.comments:Anchor").await?,
                                "attrib",
                            )
                            .await?,
                    ]),
                )
                .await?,
            )
            .await?)
        {
            call(
                world,
                "builtins:setattr",
                Args::new([
                    this.clone(),
                    world
                        .get(
                            &world.look_up("ruamel.yaml.comments:Anchor").await?,
                            "attrib",
                        )
                        .await?,
                    call(world, "ruamel.yaml.comments:Anchor", Args::default()).await?,
                ]),
            )
            .await?;
        }
        call(
            world,
            "builtins:getattr",
            Args::new([
                this.clone(),
                world
                    .get(
                        &world.look_up("ruamel.yaml.comments:Anchor").await?,
                        "attrib",
                    )
                    .await?,
            ]),
        )
        .await
    })
}

/// `ruamel.yaml.comments:CommentedBase.yaml_anchor`
fn commented_base_yaml_anchor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([
                        this.clone(),
                        world
                            .get(
                                &world.look_up("ruamel.yaml.comments:Anchor").await?,
                                "attrib",
                            )
                            .await?,
                    ]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        world.get(&this, "anchor").await
    })
}

/// `ruamel.yaml.comments:CommentedBase.yaml_set_anchor`
fn commented_base_yaml_set_anchor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let value = locals.take("value");
        let always_dump = locals.take("always_dump");
        let new_1 = value.clone();
        world
            .set(&world.get(&this, "anchor").await?, "value", new_1)
            .await?;
        let new_2 = always_dump.clone();
        world
            .set(&world.get(&this, "anchor").await?, "always_dump", new_2)
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedBase.tag`
fn commented_base_tag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([
                        this.clone(),
                        world
                            .get(&world.look_up("ruamel.yaml.comments:Tag").await?, "attrib")
                            .await?,
                    ]),
                )
                .await?,
            )
            .await?)
        {
            call(
                world,
                "builtins:setattr",
                Args::new([
                    this.clone(),
                    world
                        .get(&world.look_up("ruamel.yaml.comments:Tag").await?, "attrib")
                        .await?,
                    call(world, "ruamel.yaml.comments:Tag", Args::default()).await?,
                ]),
            )
            .await?;
        }
        call(
            world,
            "builtins:getattr",
            Args::new([
                this.clone(),
                world
                    .get(&world.look_up("ruamel.yaml.comments:Tag").await?, "attrib")
                    .await?,
            ]),
        )
        .await
    })
}

/// `ruamel.yaml.comments:CommentedBase.yaml_set_ctag`
fn commented_base_yaml_set_ctag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let value = locals.take("value");
        call(
            world,
            "builtins:setattr",
            Args::new([
                this.clone(),
                world
                    .get(&world.look_up("ruamel.yaml.comments:Tag").await?, "attrib")
                    .await?,
                value.clone(),
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedBase.copy_attributes`
fn commented_base_copy_attributes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let t = locals.take("t");
        let memo = locals.take("memo");
        let mut each_1 = Each::of(
            world,
            &list(vec![
                world
                    .get(
                        &world.look_up("ruamel.yaml.comments:Comment").await?,
                        "attrib",
                    )
                    .await?,
                world
                    .get(
                        &world.look_up("ruamel.yaml.comments:Format").await?,
                        "attrib",
                    )
                    .await?,
                world
                    .get(
                        &world.look_up("ruamel.yaml.comments:LineCol").await?,
                        "attrib",
                    )
                    .await?,
                world
                    .get(
                        &world.look_up("ruamel.yaml.comments:Anchor").await?,
                        "attrib",
                    )
                    .await?,
                world
                    .get(&world.look_up("ruamel.yaml.comments:Tag").await?, "attrib")
                    .await?,
                world.look_up("ruamel.yaml.comments:merge_attrib").await?,
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let a = thing_2;
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([this.clone(), a.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                if !memo.is_none() {
                    call(
                        world,
                        "builtins:setattr",
                        Args::new([
                            t.clone(),
                            a.clone(),
                            call(
                                world,
                                "copy:deepcopy",
                                Args::new([call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([this.clone(), a.clone(), memo.clone()]),
                                )
                                .await?]),
                            )
                            .await?,
                        ]),
                    )
                    .await?;
                } else {
                    call(
                        world,
                        "builtins:setattr",
                        Args::new([
                            t.clone(),
                            a.clone(),
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([this.clone(), a.clone()]),
                            )
                            .await?,
                        ]),
                    )
                    .await?;
                }
            }
        }
        Ok(t.clone())
    })
}

/// `ruamel.yaml.comments:CommentedBase._yaml_add_eol_comment`
fn commented_base_yaml_add_eol_comment_2(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        return Err(raised(world, &world.name("builtins:NotImplementedError")?).await);
    })
}

/// `ruamel.yaml.comments:CommentedBase._yaml_get_pre_comment`
fn commented_base_yaml_get_pre_comment(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        return Err(raised(world, &world.name("builtins:NotImplementedError")?).await);
    })
}

/// `ruamel.yaml.comments:CommentedBase._yaml_get_column`
fn commented_base_yaml_get_column(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        return Err(raised(world, &world.name("builtins:NotImplementedError")?).await);
    })
}

/// `ruamel.yaml.comments:CommentedSeq.__init__`
fn commented_seq_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let args_ = locals.take("args");
        let kw = locals.take("kw");
        world
            .call(
                &world.name("builtins:list")?,
                "__init__",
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

/// `ruamel.yaml.comments:CommentedSeq.__getsingleitem__`
fn commented_seq_getsingleitem(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let idx = locals.take("idx");
        world
            .call(
                &world.name("builtins:list")?,
                "__getitem__",
                Args::new([this.clone(), idx.clone()]),
            )
            .await
    })
}

/// `ruamel.yaml.comments:CommentedSeq.__setsingleitem__`
fn commented_seq_setsingleitem(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let idx = locals.take("idx");
        let mut value = locals.take("value");
        if ordered(
            world,
            &idx,
            &call(world, "builtins:len", Args::new([this.clone()])).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            if world
                .is_instance(&value, &world.name("builtins:str")?)
                .await?
                && !(world
                    .is_instance(
                        &value,
                        &world.look_up("ruamel.yaml.comments:ScalarString").await?,
                    )
                    .await?)
                && world
                    .is_instance(
                        &item(world, &this, &idx).await?,
                        &world.look_up("ruamel.yaml.comments:ScalarString").await?,
                    )
                    .await?
            {
                value = world
                    .call(
                        &call(
                            world,
                            "builtins:type",
                            Args::new([item(world, &this, &idx).await?]),
                        )
                        .await?,
                        "__call__",
                        Args::new([value.clone()]),
                    )
                    .await?;
            }
        }
        world
            .call(
                &world.name("builtins:list")?,
                "__setitem__",
                Args::new([this.clone(), idx.clone(), value.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedSeq.__delsingleitem__`
fn commented_seq_delsingleitem(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let idx = locals.take("idx");
        world
            .call(
                &world.name("builtins:list")?,
                "__delitem__",
                Args::new([this.clone(), idx.clone()]),
            )
            .await?;
        world
            .call(
                &world.get(&this, "ca.items").await?,
                "pop",
                Args::new([idx.clone(), Val::None]),
            )
            .await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:sorted",
                Args::new([world.get(&this, "ca.items").await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let list_index = thing_2;
            if ordered(world, &list_index, &idx, std::cmp::Ordering::is_lt).await? {
                continue;
            }
            let new_3 = world
                .call(
                    &world.get(&this, "ca.items").await?,
                    "pop",
                    Args::new([list_index.clone()]),
                )
                .await?;
            put_item(
                world,
                &world.get(&this, "ca.items").await?,
                &op(world, Op::Sub, &list_index, &Val::Int(1)).await?,
                new_3,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedSeq.__len__`
fn commented_seq_len(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.name("builtins:list")?,
                "__len__",
                Args::new([this.clone()]),
            )
            .await
    })
}

/// `ruamel.yaml.comments:CommentedSeq.insert`
fn commented_seq_insert(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let idx = locals.take("idx");
        let val = locals.take("val");
        world
            .call(
                &world.name("builtins:list")?,
                "insert",
                Args::new([this.clone(), idx.clone(), val.clone()]),
            )
            .await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:sorted",
                Args::new([world.get(&this, "ca.items").await?]).with("reverse", Val::Bool(true)),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let list_index = thing_2;
            if ordered(world, &list_index, &idx, std::cmp::Ordering::is_lt).await? {
                break;
            }
            let new_3 = world
                .call(
                    &world.get(&this, "ca.items").await?,
                    "pop",
                    Args::new([list_index.clone()]),
                )
                .await?;
            put_item(
                world,
                &world.get(&this, "ca.items").await?,
                &op(world, Op::Add, &list_index, &Val::Int(1)).await?,
                new_3,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedSeq.extend`
fn commented_seq_extend(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let val = locals.take("val");
        world
            .call(
                &world.name("builtins:list")?,
                "extend",
                Args::new([this.clone(), val.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedSeq.__eq__`
fn commented_seq_eq(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let other = locals.take("other");
        world
            .call(
                &world.name("builtins:list")?,
                "__eq__",
                Args::new([this.clone(), other.clone()]),
            )
            .await
    })
}

/// `ruamel.yaml.comments:CommentedSeq._yaml_add_comment`
fn commented_seq_yaml_add_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let comment = locals.take("comment");
        let key = locals.take("key");
        if !is_same(&key, &world.look_up("ruamel.yaml.comments:NotNone").await?) {
            world
                .call(
                    &this,
                    "yaml_key_comment_extend",
                    Args::new([key.clone(), comment.clone()]),
                )
                .await?;
        } else {
            let new_1 = comment.clone();
            world
                .set(&world.get(&this, "ca").await?, "comment", new_1)
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedSeq._yaml_add_eol_comment`
fn commented_seq_yaml_add_eol_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let comment = locals.take("comment");
        let key = locals.take("key");
        world
            .call(
                &this,
                "_yaml_add_comment",
                Args::new([comment.clone()]).with("key", key.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedSeq._yaml_get_columnX`
fn commented_seq_yaml_get_column_x(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        world
            .get(
                &item(
                    world,
                    &item(world, &world.get(&this, "ca.items").await?, &key).await?,
                    &Val::Int(0),
                )
                .await?,
                "start_mark.column",
            )
            .await
    })
}

/// `ruamel.yaml.comments:CommentedSeq._yaml_get_column`
fn commented_seq_yaml_get_column(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let mut column = Val::None;
        let mut sel_idx = Val::None;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                op(world, Op::Sub, &key, &Val::Int(1)).await?,
                op(world, Op::Add, &key, &Val::Int(1)).await?,
            ]),
        )
        .await?;
        let pre = part_1;
        let post = part_2;
        if contains(world, &world.get(&this, "ca.items").await?, &pre).await? {
            sel_idx = pre.clone();
        } else if contains(world, &world.get(&this, "ca.items").await?, &post).await? {
            sel_idx = post.clone();
        } else {
            let mut each_3 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([this.clone()])).await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let row_idx = part_5;
                let _k1 = part_6;
                if ordered(world, &row_idx, &key, std::cmp::Ordering::is_ge).await? {
                    break;
                }
                if !contains(world, &world.get(&this, "ca.items").await?, &row_idx).await? {
                    continue;
                }
                sel_idx = row_idx.clone();
            }
        }
        if !sel_idx.is_none() {
            column = world
                .call(&this, "_yaml_get_columnX", Args::new([sel_idx.clone()]))
                .await?;
        }
        Ok(column.clone())
    })
}

/// `ruamel.yaml.comments:CommentedSeq._yaml_get_pre_comment`
fn commented_seq_yaml_get_pre_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut pre_comments = list(vec![]);
        if world.get(&this, "ca.comment").await?.is_none() {
            let new_1 = list(vec![Val::None, pre_comments.clone()]);
            world
                .set(&world.get(&this, "ca").await?, "comment", new_1)
                .await?;
        } else {
            pre_comments =
                item(world, &world.get(&this, "ca.comment").await?, &Val::Int(1)).await?;
        }
        Ok(pre_comments.clone())
    })
}

/// `ruamel.yaml.comments:CommentedSeq._yaml_clear_pre_comment`
fn commented_seq_yaml_clear_pre_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let pre_comments = list(vec![]);
        if world.get(&this, "ca.comment").await?.is_none() {
            let new_1 = list(vec![Val::None, pre_comments.clone()]);
            world
                .set(&world.get(&this, "ca").await?, "comment", new_1)
                .await?;
        } else {
            let new_2 = pre_comments.clone();
            put_item(
                world,
                &world.get(&this, "ca.comment").await?,
                &Val::Int(1),
                new_2,
            )
            .await?;
        }
        Ok(pre_comments.clone())
    })
}

/// `ruamel.yaml.comments:CommentedSeq.__deepcopy__`
fn commented_seq_deepcopy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let memo = locals.take("memo");
        let res = world.call(&this, "__class__", Args::default()).await?;
        let new_1 = res.clone();
        put_item(
            world,
            &memo,
            &call(world, "builtins:id", Args::new([this.clone()])).await?,
            new_1,
        )
        .await?;
        let mut each_2 = Each::of(world, &this).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let k = thing_3;
            world
                .call(
                    &res,
                    "append",
                    Args::new([
                        call(world, "copy:deepcopy", Args::new([k.clone(), memo.clone()])).await?,
                    ]),
                )
                .await?;
            world
                .call(
                    &this,
                    "copy_attributes",
                    Args::new([res.clone()]).with("memo", memo.clone()),
                )
                .await?;
        }
        Ok(res.clone())
    })
}

/// `ruamel.yaml.comments:CommentedSeq.__add__`
fn commented_seq_add(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let other = locals.take("other");
        world
            .call(
                &world.name("builtins:list")?,
                "__add__",
                Args::new([this.clone(), other.clone()]),
            )
            .await
    })
}

/// `ruamel.yaml.comments:CommentedSeq.sort`
fn commented_seq_sort(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let reverse = locals.take("reverse");
        let mut tmp_lst = Val::None;
        if key.is_none() {
            tmp_lst = call(
                world,
                "builtins:sorted",
                Args::new([call(
                    world,
                    "builtins:zip",
                    Args::new([
                        this.clone(),
                        call(
                            world,
                            "builtins:range",
                            Args::new([
                                call(world, "builtins:len", Args::new([this.clone()])).await?
                            ]),
                        )
                        .await?,
                    ]),
                )
                .await?])
                .with("reverse", reverse.clone()),
            )
            .await?;
            world
                .call(
                    &world.name("builtins:list")?,
                    "__init__",
                    Args::new([
                        this.clone(),
                        list({
                            let mut all_1 = Vec::new();
                            let mut each_2 = Each::of(world, &tmp_lst).await?;
                            while let Some(thing_3) = each_2.next(world).await? {
                                let x_2 = thing_3;
                                all_1.push(item(world, &x_2, &Val::Int(0)).await?);
                            }
                            all_1
                        }),
                    ]),
                )
                .await?;
        } else {
            tmp_lst = call(
                world,
                "builtins:sorted",
                Args::new([call(
                    world,
                    "builtins:zip",
                    Args::new([
                        call(
                            world,
                            "builtins:map",
                            Args::new([
                                key.clone(),
                                world
                                    .call(
                                        &world.name("builtins:list")?,
                                        "__iter__",
                                        Args::new([this.clone()]),
                                    )
                                    .await?,
                            ]),
                        )
                        .await?,
                        call(
                            world,
                            "builtins:range",
                            Args::new([
                                call(world, "builtins:len", Args::new([this.clone()])).await?
                            ]),
                        )
                        .await?,
                    ]),
                )
                .await?])
                .with("reverse", reverse.clone()),
            )
            .await?;
            world
                .call(
                    &world.name("builtins:list")?,
                    "__init__",
                    Args::new([
                        this.clone(),
                        list({
                            let mut all_4 = Vec::new();
                            let mut each_5 = Each::of(world, &tmp_lst).await?;
                            while let Some(thing_6) = each_5.next(world).await? {
                                let x_2 = thing_6;
                                all_4.push(
                                    world
                                        .call(
                                            &world.name("builtins:list")?,
                                            "__getitem__",
                                            Args::new([
                                                this.clone(),
                                                item(world, &x_2, &Val::Int(1)).await?,
                                            ]),
                                        )
                                        .await?,
                                );
                            }
                            all_4
                        }),
                    ]),
                )
                .await?;
        }
        let itm = world.get(&this, "ca.items").await?;
        let new_7 = NewDict::default().done();
        world
            .set(&world.get(&this, "ca").await?, "_items", new_7)
            .await?;
        let mut each_8 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([tmp_lst.clone()])).await?,
        )
        .await?;
        while let Some(thing_9) = each_8.next(world).await? {
            let [part_10, part_11] = unpack(world, &thing_9).await?;
            let idx = part_10;
            let x = part_11;
            let old_index = item(world, &x, &Val::Int(1)).await?;
            if contains(world, &itm, &old_index).await? {
                let new_12 = item(world, &itm, &old_index).await?;
                put_item(world, &world.get(&this, "ca.items").await?, &idx, new_12).await?;
            }
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedSeq.__repr__`
fn commented_seq_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.name("builtins:list")?,
                "__repr__",
                Args::new([this.clone()]),
            )
            .await
    })
}

/// `ruamel.yaml.comments:CommentedKeySeq._yaml_add_comment`
fn commented_key_seq_yaml_add_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let comment = locals.take("comment");
        let key = locals.take("key");
        if !is_same(&key, &world.look_up("ruamel.yaml.comments:NotNone").await?) {
            world
                .call(
                    &this,
                    "yaml_key_comment_extend",
                    Args::new([key.clone(), comment.clone()]),
                )
                .await?;
        } else {
            let new_1 = comment.clone();
            world
                .set(&world.get(&this, "ca").await?, "comment", new_1)
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedKeySeq._yaml_add_eol_comment`
fn commented_key_seq_yaml_add_eol_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let comment = locals.take("comment");
        let key = locals.take("key");
        world
            .call(
                &this,
                "_yaml_add_comment",
                Args::new([comment.clone()]).with("key", key.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedKeySeq._yaml_get_columnX`
fn commented_key_seq_yaml_get_column_x(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        world
            .get(
                &item(
                    world,
                    &item(world, &world.get(&this, "ca.items").await?, &key).await?,
                    &Val::Int(0),
                )
                .await?,
                "start_mark.column",
            )
            .await
    })
}

/// `ruamel.yaml.comments:CommentedKeySeq._yaml_get_column`
fn commented_key_seq_yaml_get_column(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let mut column = Val::None;
        let mut sel_idx = Val::None;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                op(world, Op::Sub, &key, &Val::Int(1)).await?,
                op(world, Op::Add, &key, &Val::Int(1)).await?,
            ]),
        )
        .await?;
        let pre = part_1;
        let post = part_2;
        if contains(world, &world.get(&this, "ca.items").await?, &pre).await? {
            sel_idx = pre.clone();
        } else if contains(world, &world.get(&this, "ca.items").await?, &post).await? {
            sel_idx = post.clone();
        } else {
            let mut each_3 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([this.clone()])).await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let row_idx = part_5;
                let _k1 = part_6;
                if ordered(world, &row_idx, &key, std::cmp::Ordering::is_ge).await? {
                    break;
                }
                if !contains(world, &world.get(&this, "ca.items").await?, &row_idx).await? {
                    continue;
                }
                sel_idx = row_idx.clone();
            }
        }
        if !sel_idx.is_none() {
            column = world
                .call(&this, "_yaml_get_columnX", Args::new([sel_idx.clone()]))
                .await?;
        }
        Ok(column.clone())
    })
}

/// `ruamel.yaml.comments:CommentedKeySeq._yaml_get_pre_comment`
fn commented_key_seq_yaml_get_pre_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut pre_comments = list(vec![]);
        if world.get(&this, "ca.comment").await?.is_none() {
            let new_1 = list(vec![Val::None, pre_comments.clone()]);
            world
                .set(&world.get(&this, "ca").await?, "comment", new_1)
                .await?;
        } else {
            pre_comments =
                item(world, &world.get(&this, "ca.comment").await?, &Val::Int(1)).await?;
        }
        Ok(pre_comments.clone())
    })
}

/// `ruamel.yaml.comments:CommentedKeySeq._yaml_clear_pre_comment`
fn commented_key_seq_yaml_clear_pre_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let pre_comments = list(vec![]);
        if world.get(&this, "ca.comment").await?.is_none() {
            let new_1 = list(vec![Val::None, pre_comments.clone()]);
            world
                .set(&world.get(&this, "ca").await?, "comment", new_1)
                .await?;
        } else {
            let new_2 = pre_comments.clone();
            put_item(
                world,
                &world.get(&this, "ca.comment").await?,
                &Val::Int(1),
                new_2,
            )
            .await?;
        }
        Ok(pre_comments.clone())
    })
}

/// `ruamel.yaml.comments:CommentedMapView.__init__`
fn commented_map_view_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mapping = locals.take("mapping");
        world.set(&this, "_mapping", mapping.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedMapView.__len__`
fn commented_map_view_len(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let count = call(
            world,
            "builtins:len",
            Args::new([world.get(&this, "_mapping").await?]),
        )
        .await?;
        Ok(count.clone())
    })
}

/// `ruamel.yaml.comments:CommentedMapKeysView._from_iterable`
fn commented_map_keys_view_from_iterable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let it = locals.take("it");
        call(world, "builtins:set", Args::new([it.clone()])).await
    })
}

/// `ruamel.yaml.comments:CommentedMapKeysView.__contains__`
fn commented_map_keys_view_contains(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        Ok(Val::Bool(
            contains(world, &world.get(&this, "_mapping").await?, &key).await?,
        ))
    })
}

/// `ruamel.yaml.comments:CommentedMapKeysView.__iter__`
fn commented_map_keys_view_iter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut each_1 = Each::of(world, &world.get(&this, "_mapping").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let x = thing_2;
            locals.give(x.clone()).await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedMapItemsView._from_iterable`
fn commented_map_items_view_from_iterable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let it = locals.take("it");
        call(world, "builtins:set", Args::new([it.clone()])).await
    })
}

/// `ruamel.yaml.comments:CommentedMapItemsView.__contains__`
fn commented_map_items_view_contains(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let item_ = locals.take("item");
        let [part_1, part_2] = unpack(world, &item_).await?;
        let key = part_1;
        let value = part_2;
        let mut v = Val::None;
        let mut done_3 = block(async {
            v = item(world, &world.get(&this, "_mapping").await?, &key).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:KeyError")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        } else if matches!(done_3, Ok(Flow::Next)) {
            done_3 = block(async {
                return Ok(Flow::Return(Val::Bool(equal(world, &v, &value).await?)));
            })
            .await;
        }
        match done_3? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedMapItemsView.__iter__`
fn commented_map_items_view_iter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world.get(&this, "_mapping").await?,
                    "_keys",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let key = thing_2;
            locals
                .give(Val::tuple([
                    key.clone(),
                    item(world, &world.get(&this, "_mapping").await?, &key).await?,
                ]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedMapValuesView.__contains__`
fn commented_map_values_view_contains(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let value = locals.take("value");
        let mut each_1 = Each::of(world, &world.get(&this, "_mapping").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let key = thing_2;
            if equal(
                world,
                &value,
                &item(world, &world.get(&this, "_mapping").await?, &key).await?,
            )
            .await?
            {
                return Ok(Val::Bool(true));
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `ruamel.yaml.comments:CommentedMapValuesView.__iter__`
fn commented_map_values_view_iter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world.get(&this, "_mapping").await?,
                    "_keys",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let key = thing_2;
            locals
                .give(item(world, &world.get(&this, "_mapping").await?, &key).await?)
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedMap.__init__`
fn commented_map_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let args_ = locals.take("args");
        let kw = locals.take("kw");
        world
            .set(
                &this,
                "_ok",
                call(world, "builtins:set", Args::default()).await?,
            )
            .await?;
        world.set(&this, "_ref", list(vec![])).await?;
        world
            .call(
                &world.look_up("ruamel.yaml.comments:ordereddict").await?,
                "__init__",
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

/// `ruamel.yaml.comments:CommentedMap._yaml_add_comment`
fn commented_map_yaml_add_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let comment = locals.take("comment");
        let key = locals.take("key");
        let value = locals.take("value");
        if !is_same(&key, &world.look_up("ruamel.yaml.comments:NotNone").await?) {
            world
                .call(
                    &this,
                    "yaml_key_comment_extend",
                    Args::new([key.clone(), comment.clone()]),
                )
                .await?;
            return Ok(Val::None);
        }
        if !is_same(
            &value,
            &world.look_up("ruamel.yaml.comments:NotNone").await?,
        ) {
            world
                .call(
                    &this,
                    "yaml_value_comment_extend",
                    Args::new([value.clone(), comment.clone()]),
                )
                .await?;
        } else {
            let new_1 = comment.clone();
            world
                .set(&world.get(&this, "ca").await?, "comment", new_1)
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedMap._yaml_add_eol_comment`
fn commented_map_yaml_add_eol_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let comment = locals.take("comment");
        let key = locals.take("key");
        world
            .call(
                &this,
                "_yaml_add_comment",
                Args::new([comment.clone()]).with("value", key.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedMap._yaml_get_columnX`
fn commented_map_yaml_get_column_x(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        world
            .get(
                &item(
                    world,
                    &item(world, &world.get(&this, "ca.items").await?, &key).await?,
                    &Val::Int(2),
                )
                .await?,
                "start_mark.column",
            )
            .await
    })
}

/// `ruamel.yaml.comments:CommentedMap._yaml_get_column`
fn commented_map_yaml_get_column(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let mut column = Val::None;
        let mut sel_idx = Val::None;
        let [part_1, part_2, part_3] =
            unpack(world, &Val::tuple([Val::None, Val::None, Val::None])).await?;
        let mut pre = part_1;
        let mut post = part_2;
        let mut last = part_3;
        let mut each_4 = Each::of(world, &this).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let x = thing_5;
            if !pre.is_none() && (!equal(world, &x, &key).await?) {
                post = x.clone();
                break;
            }
            if equal(world, &x, &key).await? {
                pre = last.clone();
            }
            last = x.clone();
        }
        if contains(world, &world.get(&this, "ca.items").await?, &pre).await? {
            sel_idx = pre.clone();
        } else if contains(world, &world.get(&this, "ca.items").await?, &post).await? {
            sel_idx = post.clone();
        } else {
            let mut each_6 = Each::of(world, &this).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let k1 = thing_7;
                if ordered(world, &k1, &key, std::cmp::Ordering::is_ge).await? {
                    break;
                }
                if !contains(world, &world.get(&this, "ca.items").await?, &k1).await? {
                    continue;
                }
                sel_idx = k1.clone();
            }
        }
        if !sel_idx.is_none() {
            column = world
                .call(&this, "_yaml_get_columnX", Args::new([sel_idx.clone()]))
                .await?;
        }
        Ok(column.clone())
    })
}

/// `ruamel.yaml.comments:CommentedMap._yaml_get_pre_comment`
fn commented_map_yaml_get_pre_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut pre_comments = list(vec![]);
        if world.get(&this, "ca.comment").await?.is_none() {
            let new_1 = list(vec![Val::None, pre_comments.clone()]);
            world
                .set(&world.get(&this, "ca").await?, "comment", new_1)
                .await?;
        } else {
            pre_comments =
                item(world, &world.get(&this, "ca.comment").await?, &Val::Int(1)).await?;
        }
        Ok(pre_comments.clone())
    })
}

/// `ruamel.yaml.comments:CommentedMap._yaml_clear_pre_comment`
fn commented_map_yaml_clear_pre_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let pre_comments = list(vec![]);
        if world.get(&this, "ca.comment").await?.is_none() {
            let new_1 = list(vec![Val::None, pre_comments.clone()]);
            world
                .set(&world.get(&this, "ca").await?, "comment", new_1)
                .await?;
        } else {
            let new_2 = pre_comments.clone();
            put_item(
                world,
                &world.get(&this, "ca.comment").await?,
                &Val::Int(1),
                new_2,
            )
            .await?;
        }
        Ok(pre_comments.clone())
    })
}

/// `ruamel.yaml.comments:CommentedMap.update`
fn commented_map_update(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let vals = locals.take("vals");
        let kw = locals.take("kw");
        let mut x = Val::None;
        let mut done_1 = block(async {
            world
                .call(
                    &world.look_up("ruamel.yaml.comments:ordereddict").await?,
                    "update",
                    Args::new([this.clone()])
                        .all(&vals, world)
                        .await?
                        .all_named(&kw, world)
                        .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:TypeError")?).await? {
                done_1 = block(async {
                    let mut each_3 =
                        Each::of(world, &item(world, &vals, &Val::Int(0)).await?).await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        x = thing_4;
                        put_item(
                            world,
                            &this,
                            &x,
                            item(world, &item(world, &vals, &Val::Int(0)).await?, &x).await?,
                        )
                        .await?;
                    }
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        if world.is_true(&vals).await? {
            let mut done_5 = block(async {
                world
                    .call(
                        &world.get(&this, "_ok").await?,
                        "update",
                        Args::new([world
                            .call(
                                &item(world, &vals, &Val::Int(0)).await?,
                                "keys",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:AttributeError")?).await? {
                    done_5 = block(async {
                        let mut each_7 =
                            Each::of(world, &item(world, &vals, &Val::Int(0)).await?).await?;
                        while let Some(thing_8) = each_7.next(world).await? {
                            x = thing_8;
                            world
                                .call(
                                    &world.get(&this, "_ok").await?,
                                    "add",
                                    Args::new([item(world, &x, &Val::Int(0)).await?]),
                                )
                                .await?;
                        }
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_5?;
        }
        if world.is_true(&kw).await? {
            world
                .call(
                    &world.get(&this, "_ok").await?,
                    "update",
                    Args::default()
                        .all(&world.call(&kw, "keys", Args::default()).await?, world)
                        .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedMap.insert`
fn commented_map_insert(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let pos = locals.take("pos");
        let key = locals.take("key");
        let value = locals.take("value");
        let comment = locals.take("comment");
        if contains(world, &world.get(&this, "_ok").await?, &key).await? {
            remove_item(world, &this, &key).await?;
        }
        let keys = list({
            let mut all_1 = Vec::new();
            let mut each_2 =
                Each::of(world, &world.call(&this, "keys", Args::default()).await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let k = thing_3;
                if !(contains(world, &world.get(&this, "_ok").await?, &k).await?) {
                    continue;
                }
                all_1.push(k.clone());
            }
            all_1
        });
        let mut merge_value = Val::None;
        let mut merge_pos = Val::None;
        let mut done_4 = block(async {
            merge_value = call(
                world,
                "builtins:getattr",
                Args::new([
                    this.clone(),
                    world.look_up("ruamel.yaml.comments:merge_attrib").await?,
                ]),
            )
            .await?;
            merge_pos = world.get(&merge_value, "merge_pos").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(
                world,
                &error_5,
                &Val::tuple([
                    world.name("builtins:AttributeError")?,
                    world.name("builtins:IndexError")?,
                ]),
            )
            .await?
            {
                done_4 = block(async {
                    merge_pos = Val::Int(-1);
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_4?;
        let mut idx_min = Val::None;
        let mut idx_max = Val::None;
        if ordered(world, &merge_pos, &Val::Int(0), std::cmp::Ordering::is_ge).await? {
            if ordered(world, &merge_pos, &pos, std::cmp::Ordering::is_ge).await? {
                let own_6 = merge_value.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_6, "merge_pos").await?,
                    &Val::Int(1),
                )
                .await?;
                world.set(&own_6, "merge_pos", new).await?;
                idx_min = pos.clone();
                idx_max = call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&this, "_ok").await?]),
                )
                .await?;
            } else {
                idx_min = op(world, Op::Sub, &pos, &Val::Int(1)).await?;
                idx_max = call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&this, "_ok").await?]),
                )
                .await?;
            }
        } else {
            idx_min = pos.clone();
            idx_max = call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "_ok").await?]),
            )
            .await?;
        }
        put_item(world, &this, &key, value.clone()).await?;
        let mut each_7 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([idx_min.clone(), idx_max.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let idx = thing_8;
            world
                .call(
                    &this,
                    "move_to_end",
                    Args::new([item(world, &keys, &idx).await?]),
                )
                .await?;
        }
        world
            .call(
                &world.get(&this, "_ok").await?,
                "add",
                Args::new([key.clone()]),
            )
            .await?;
        if !comment.is_none() {
            world
                .call(
                    &this,
                    "yaml_add_eol_comment",
                    Args::new([comment.clone()]).with("key", key.clone()),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedMap.mlget`
fn commented_map_mlget(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let default = locals.take("default");
        let list_ok = locals.shared("list_ok");
        if !(world
            .is_instance(&key, &world.name("builtins:list")?)
            .await?)
        {
            return world
                .call(&this, "get", Args::new([key.clone(), default.clone()]))
                .await;
        }
        let get_one_level = Shared::of(Val::None);
        get_one_level.set(world.closure(
            "ruamel.yaml.comments:CommentedMap.mlget.<locals>.get_one_level",
            &[],
            commented_map_mlget_get_one_level,
            vec![
                Param {
                    name: "key_list",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "level",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "d",
                    kind: "",
                    default: None,
                },
            ],
            &[("get_one_level", &get_one_level), ("list_ok", &list_ok)],
        ));
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &get_one_level.get(),
                        "__call__",
                        Args::new([key.clone(), Val::Int(1), this.clone()]),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:KeyError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(default.clone()));
                })
                .await;
            } else if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:IndexError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    if !world.is_true(&list_ok.get()).await? {
                        return Err(error_2.clone());
                    }
                    return Ok(Flow::Return(default.clone()));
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

/// `ruamel.yaml.comments:CommentedMap.mlget.<locals>.get_one_level`
fn commented_map_mlget_get_one_level(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key_list = locals.take("key_list");
        let level = locals.take("level");
        let d = locals.take("d");
        let get_one_level = locals.shared("get_one_level");
        let list_ok = locals.shared("list_ok");
        if !world.is_true(&list_ok.get()).await? {
            if !(world.is_instance(&d, &world.name("builtins:dict")?).await?) {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
        }
        if ordered(
            world,
            &level,
            &call(world, "builtins:len", Args::new([key_list.clone()])).await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            if ordered(
                world,
                &level,
                &call(world, "builtins:len", Args::new([key_list.clone()])).await?,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                return Err(raised(world, &world.name("builtins:IndexError")?).await);
            }
            return item(
                world,
                &d,
                &item(
                    world,
                    &key_list,
                    &op(world, Op::Sub, &level, &Val::Int(1)).await?,
                )
                .await?,
            )
            .await;
        }
        world
            .call(
                &get_one_level.get(),
                "__call__",
                Args::new([
                    key_list.clone(),
                    op(world, Op::Add, &level, &Val::Int(1)).await?,
                    item(
                        world,
                        &d,
                        &item(
                            world,
                            &key_list,
                            &op(world, Op::Sub, &level, &Val::Int(1)).await?,
                        )
                        .await?,
                    )
                    .await?,
                ]),
            )
            .await
    })
}

/// `ruamel.yaml.comments:CommentedMap.__getitem__`
fn commented_map_getitem(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.look_up("ruamel.yaml.comments:ordereddict").await?,
                        "__getitem__",
                        Args::new([this.clone(), key.clone()]),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:KeyError")?).await? {
                done_1 = block(async {
                    let mut each_3 = Each::of(
                        world,
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([
                                this.clone(),
                                world.look_up("ruamel.yaml.comments:merge_attrib").await?,
                                list(vec![]),
                            ]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let merged = thing_4;
                        if true {
                            if contains(world, &merged, &key).await? {
                                return Ok(Flow::Return(item(world, &merged, &key).await?));
                            }
                        }
                    }
                    return Err(error_2.clone());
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

/// `ruamel.yaml.comments:CommentedMap.__setitem__`
fn commented_map_setitem(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let mut value = locals.take("value");
        if contains(world, &this, &key).await? {
            if world
                .is_instance(&value, &world.name("builtins:str")?)
                .await?
                && !(world
                    .is_instance(
                        &value,
                        &world.look_up("ruamel.yaml.comments:ScalarString").await?,
                    )
                    .await?)
                && world
                    .is_instance(
                        &item(world, &this, &key).await?,
                        &world.look_up("ruamel.yaml.comments:ScalarString").await?,
                    )
                    .await?
            {
                value = world
                    .call(
                        &call(
                            world,
                            "builtins:type",
                            Args::new([item(world, &this, &key).await?]),
                        )
                        .await?,
                        "__call__",
                        Args::new([value.clone()]),
                    )
                    .await?;
            }
        }
        world
            .call(
                &world.look_up("ruamel.yaml.comments:ordereddict").await?,
                "__setitem__",
                Args::new([this.clone(), key.clone(), value.clone()]),
            )
            .await?;
        world
            .call(
                &world.get(&this, "_ok").await?,
                "add",
                Args::new([key.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedMap._unmerged_contains`
fn commented_map_unmerged_contains(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        if contains(world, &world.get(&this, "_ok").await?, &key).await? {
            return Ok(Val::Bool(true));
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedMap.__contains__`
fn commented_map_contains(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &world.look_up("ruamel.yaml.comments:ordereddict").await?,
                    "__contains__",
                    Args::new([this.clone(), key.clone()]),
                )
                .await?]),
        )
        .await
    })
}

/// `ruamel.yaml.comments:CommentedMap.get`
fn commented_map_get(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let default = locals.take("default");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&this, "__getitem__", Args::new([key.clone()]))
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            {
                done_1 = block(async {
                    return Ok(Flow::Return(default.clone()));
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

/// `ruamel.yaml.comments:CommentedMap.__repr__`
fn commented_map_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut res = text("{");
        let mut sep = text("");
        let mut each_1 =
            Each::of(world, &world.call(&this, "items", Args::default()).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let k = part_3;
            let v = part_4;
            res = change(world, Op::Add, &res, &{
                let mut shown_5 = String::new();
                shown_5 += &shown(world, &sep, ' ', "").await?;
                shown_5 += &shown(world, &k, 'r', "").await?;
                shown_5.push_str(": ");
                shown_5 += &shown(world, &v, 'r', "").await?;
                Val::from(shown_5)
            })
            .await?;
            if !world.is_true(&sep).await? {
                sep = text(", ");
            }
        }
        res = change(world, Op::Add, &res, &text("}")).await?;
        Ok(res.clone())
    })
}

/// `ruamel.yaml.comments:CommentedMap.non_merged_items`
fn commented_map_non_merged_items(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world.look_up("ruamel.yaml.comments:ordereddict").await?,
                    "__iter__",
                    Args::new([this.clone()]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let x = thing_2;
            if contains(world, &world.get(&this, "_ok").await?, &x).await? {
                locals
                    .give(Val::tuple([
                        x.clone(),
                        world
                            .call(
                                &world.look_up("ruamel.yaml.comments:ordereddict").await?,
                                "__getitem__",
                                Args::new([this.clone(), x.clone()]),
                            )
                            .await?,
                    ]))
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedMap.__delitem__`
fn commented_map_delitem(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let mut merge_value = Val::None;
        let mut merge_pos = Val::None;
        let mut done_1 = block(async {
            merge_value = call(
                world,
                "builtins:getattr",
                Args::new([
                    this.clone(),
                    world.look_up("ruamel.yaml.comments:merge_attrib").await?,
                ]),
            )
            .await?;
            merge_pos = world.get(&merge_value, "merge_pos").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async {
                    merge_pos = Val::Int(-1);
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        if ordered(world, &merge_pos, &Val::Int(0), std::cmp::Ordering::is_ge).await? {
            let mut done_3 = block(async {
                let pos = world
                    .call(
                        &call(
                            world,
                            "builtins:list",
                            Args::new([world
                                .call(
                                    &world.look_up("ruamel.yaml.comments:ordereddict").await?,
                                    "keys",
                                    Args::new([this.clone()]),
                                )
                                .await?]),
                        )
                        .await?,
                        "index",
                        Args::new([key.clone()]),
                    )
                    .await?;
                if ordered(world, &merge_pos, &pos, std::cmp::Ordering::is_gt).await? {
                    let own_4 = merge_value.clone();
                    let new = change(
                        world,
                        Op::Sub,
                        &world.get(&own_4, "merge_pos").await?,
                        &Val::Int(1),
                    )
                    .await?;
                    world.set(&own_4, "merge_pos", new).await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_3 {
                let error_5 = error_5.clone();
                if takes(world, &error_5, &world.name("builtins:ValueError")?).await? {
                    done_3 = block(async { Ok(Flow::Next) }).await;
                }
            }
            done_3?;
        }
        world
            .call(
                &world.get(&this, "_ok").await?,
                "discard",
                Args::new([key.clone()]),
            )
            .await?;
        world
            .call(
                &world.look_up("ruamel.yaml.comments:ordereddict").await?,
                "__delitem__",
                Args::new([this.clone(), key.clone()]),
            )
            .await?;
        let mut each_6 = Each::of(world, &world.get(&this, "_ref").await?).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let referer = thing_7;
            world
                .call(&referer, "update_key_value", Args::new([key.clone()]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedMap.__iter__`
fn commented_map_iter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world.look_up("ruamel.yaml.comments:ordereddict").await?,
                    "__iter__",
                    Args::new([this.clone()]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let x = thing_2;
            locals.give(x.clone()).await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedMap.pop`
fn commented_map_pop(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let default = locals.take("default");
        let mut result = Val::None;
        let mut done_1 = block(async {
            result = item(world, &this, &key).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:KeyError")?).await? {
                done_1 = block(async {
                    if is_same(
                        &default,
                        &world.look_up("ruamel.yaml.comments:NotNone").await?,
                    ) {
                        return Err(error_2.clone());
                    }
                    return Ok(Flow::Return(default.clone()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        remove_item(world, &this, &key).await?;
        Ok(result.clone())
    })
}

/// `ruamel.yaml.comments:CommentedMap._keys`
fn commented_map_keys(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world.look_up("ruamel.yaml.comments:ordereddict").await?,
                    "__iter__",
                    Args::new([this.clone()]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let x = thing_2;
            locals.give(x.clone()).await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedMap.__len__`
fn commented_map_len(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:int",
            Args::new([world
                .call(
                    &world.look_up("ruamel.yaml.comments:ordereddict").await?,
                    "__len__",
                    Args::new([this.clone()]),
                )
                .await?]),
        )
        .await
    })
}

/// `ruamel.yaml.comments:CommentedMap.__eq__`
fn commented_map_eq(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let other = locals.take("other");
        call(
            world,
            "builtins:bool",
            Args::new([Val::Bool(
                equal(
                    world,
                    &call(world, "builtins:dict", Args::new([this.clone()])).await?,
                    &other,
                )
                .await?,
            )]),
        )
        .await
    })
}

/// `ruamel.yaml.comments:CommentedMap.keys`
fn commented_map_keys_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "ruamel.yaml.comments:CommentedMapKeysView",
            Args::new([this.clone()]),
        )
        .await
    })
}

/// `ruamel.yaml.comments:CommentedMap.values`
fn commented_map_values(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "ruamel.yaml.comments:CommentedMapValuesView",
            Args::new([this.clone()]),
        )
        .await
    })
}

/// `ruamel.yaml.comments:CommentedMap._items`
fn commented_map_items(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world.look_up("ruamel.yaml.comments:ordereddict").await?,
                    "__iter__",
                    Args::new([this.clone()]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let x = thing_2;
            locals
                .give(Val::tuple([
                    x.clone(),
                    world
                        .call(
                            &world.look_up("ruamel.yaml.comments:ordereddict").await?,
                            "__getitem__",
                            Args::new([this.clone(), x.clone()]),
                        )
                        .await?,
                ]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedMap.items`
fn commented_map_items_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "ruamel.yaml.comments:CommentedMapItemsView",
            Args::new([this.clone()]),
        )
        .await
    })
}

/// `ruamel.yaml.comments:CommentedMap.merge`
fn commented_map_merge(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([
                        this.clone(),
                        world.look_up("ruamel.yaml.comments:merge_attrib").await?,
                    ]),
                )
                .await?,
            )
            .await?)
        {
            call(
                world,
                "builtins:setattr",
                Args::new([
                    this.clone(),
                    world.look_up("ruamel.yaml.comments:merge_attrib").await?,
                    list(vec![]),
                ]),
            )
            .await?;
        }
        call(
            world,
            "builtins:getattr",
            Args::new([
                this.clone(),
                world.look_up("ruamel.yaml.comments:merge_attrib").await?,
            ]),
        )
        .await
    })
}

/// `ruamel.yaml.comments:CommentedMap.copy`
fn commented_map_copy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let x = world
            .call(
                &call(world, "builtins:type", Args::new([this.clone()])).await?,
                "__call__",
                Args::default(),
            )
            .await?;
        let mut each_1 =
            Each::of(world, &world.call(&this, "_items", Args::default()).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let k = part_3;
            let v = part_4;
            put_item(world, &x, &k, v.clone()).await?;
        }
        world
            .call(&this, "copy_attributes", Args::new([x.clone()]))
            .await?;
        Ok(x.clone())
    })
}

/// `ruamel.yaml.comments:CommentedMap.add_referent`
fn commented_map_add_referent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let cm = locals.take("cm");
        if !contains(world, &world.get(&this, "_ref").await?, &cm).await? {
            world
                .call(
                    &world.get(&this, "_ref").await?,
                    "append",
                    Args::new([cm.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedMap.add_yaml_merge`
fn commented_map_add_yaml_merge(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let value = locals.take("value");
        if !(!(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([
                        this.clone(),
                        world.look_up("ruamel.yaml.comments:merge_attrib").await?,
                    ]),
                )
                .await?,
            )
            .await?))
        {
            return Err(raised(
                world,
                &call(world, "builtins:AssertionError", Args::default()).await?,
            )
            .await);
        }
        call(
            world,
            "builtins:setattr",
            Args::new([
                this.clone(),
                world.look_up("ruamel.yaml.comments:merge_attrib").await?,
                value.clone(),
            ]),
        )
        .await?;
        let mut k1 = Val::None;
        let mut v1 = Val::None;
        let mut each_1 = Each::of(world, &value).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let v = thing_2;
            if true {
                world
                    .call(&v, "add_referent", Args::new([this.clone()]))
                    .await?;
                let mut each_3 =
                    Each::of(world, &world.call(&v, "items", Args::default()).await?).await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let [part_5, part_6] = unpack(world, &thing_4).await?;
                    k1 = part_5;
                    v1 = part_6;
                    if world
                        .is_true(
                            &world
                                .call(
                                    &world.look_up("ruamel.yaml.comments:ordereddict").await?,
                                    "__contains__",
                                    Args::new([this.clone(), k1.clone()]),
                                )
                                .await?,
                        )
                        .await?
                    {
                        continue;
                    }
                    world
                        .call(
                            &world.look_up("ruamel.yaml.comments:ordereddict").await?,
                            "__setitem__",
                            Args::new([this.clone(), k1.clone(), v1.clone()]),
                        )
                        .await?;
                }
            }
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedMap.update_key_value`
fn commented_map_update_key_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        if contains(world, &world.get(&this, "_ok").await?, &key).await? {
            return Ok(Val::None);
        }
        let mut each_1 = Each::of(world, &world.get(&this, "merge").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let v = thing_2;
            if contains(world, &item(world, &v, &Val::Int(1)).await?, &key).await? {
                world
                    .call(
                        &world.look_up("ruamel.yaml.comments:ordereddict").await?,
                        "__setitem__",
                        Args::new([
                            this.clone(),
                            key.clone(),
                            item(world, &item(world, &v, &Val::Int(1)).await?, &key).await?,
                        ]),
                    )
                    .await?;
                return Ok(Val::None);
            }
        }
        world
            .call(
                &world.look_up("ruamel.yaml.comments:ordereddict").await?,
                "__delitem__",
                Args::new([this.clone(), key.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedMap.__deepcopy__`
fn commented_map_deepcopy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let memo = locals.take("memo");
        let res = world.call(&this, "__class__", Args::default()).await?;
        let new_1 = res.clone();
        put_item(
            world,
            &memo,
            &call(world, "builtins:id", Args::new([this.clone()])).await?,
            new_1,
        )
        .await?;
        let mut each_2 = Each::of(world, &this).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let k = thing_3;
            put_item(
                world,
                &res,
                &k,
                call(
                    world,
                    "copy:deepcopy",
                    Args::new([item(world, &this, &k).await?, memo.clone()]),
                )
                .await?,
            )
            .await?;
        }
        world
            .call(
                &this,
                "copy_attributes",
                Args::new([res.clone()]).with("memo", memo.clone()),
            )
            .await?;
        Ok(res.clone())
    })
}

/// `ruamel.yaml.comments:raise_immutable`
fn raise_immutable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        return Err(raised(
            world,
            &call(
                world,
                "builtins:TypeError",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1 += &shown(world, &world.get(&cls, "__name__").await?, ' ', "").await?;
                    shown_1.push_str(" objects are immutable");
                    Val::from(shown_1)
                }]),
            )
            .await?,
        )
        .await);
    })
}

/// `ruamel.yaml.comments:CommentedKeyMap.__init__`
fn commented_key_map_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let args_ = locals.take("args");
        let kw = locals.take("kw");
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([this.clone(), text("_od")]),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "ruamel.yaml.comments:raise_immutable",
                Args::new([this.clone()]),
            )
            .await?;
        }
        let mut done_1 = block(async {
            world
                .set(
                    &this,
                    "_od",
                    call(
                        world,
                        "ruamel.yaml.comments:ordereddict",
                        Args::default()
                            .all(&args_, world)
                            .await?
                            .all_named(&kw, world)
                            .await?,
                    )
                    .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:TypeError")?).await? {
                done_1 = block(async {
                    return Err(error_2.clone());
                })
                .await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedKeyMap.__getitem__`
fn commented_key_map_getitem(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let index = locals.take("index");
        item(world, &world.get(&this, "_od").await?, &index).await
    })
}

/// `ruamel.yaml.comments:CommentedKeyMap.__iter__`
fn commented_key_map_iter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut each_1 = Each::of(
            world,
            &world
                .call(&world.get(&this, "_od").await?, "__iter__", Args::default())
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let x = thing_2;
            locals.give(x.clone()).await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedKeyMap.__len__`
fn commented_key_map_len(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:len",
            Args::new([world.get(&this, "_od").await?]),
        )
        .await
    })
}

/// `ruamel.yaml.comments:CommentedKeyMap.__hash__`
fn commented_key_map_hash(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:hash",
            Args::new([call(
                world,
                "builtins:tuple",
                Args::new([world.call(&this, "items", Args::default()).await?]),
            )
            .await?]),
        )
        .await
    })
}

/// `ruamel.yaml.comments:CommentedKeyMap.__repr__`
fn commented_key_map_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([
                        this.clone(),
                        world.look_up("ruamel.yaml.comments:merge_attrib").await?,
                    ]),
                )
                .await?,
            )
            .await?)
        {
            return world
                .call(&world.get(&this, "_od").await?, "__repr__", Args::default())
                .await;
        }
        op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &text("ordereddict("),
                &call(
                    world,
                    "builtins:repr",
                    Args::new([call(
                        world,
                        "builtins:list",
                        Args::new([world
                            .call(&world.get(&this, "_od").await?, "items", Args::default())
                            .await?]),
                    )
                    .await?]),
                )
                .await?,
            )
            .await?,
            &text(")"),
        )
        .await
    })
}

/// `ruamel.yaml.comments:CommentedKeyMap.fromkeys`
fn commented_key_map_fromkeys(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let keys = locals.take("keys");
        let v = locals.take("v");
        call(
            world,
            "ruamel.yaml.comments:CommentedKeyMap",
            Args::new([world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([keys.clone(), v.clone()]),
                )
                .await?]),
        )
        .await
    })
}

/// `ruamel.yaml.comments:CommentedKeyMap._yaml_add_comment`
fn commented_key_map_yaml_add_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let comment = locals.take("comment");
        let key = locals.take("key");
        if !is_same(&key, &world.look_up("ruamel.yaml.comments:NotNone").await?) {
            world
                .call(
                    &this,
                    "yaml_key_comment_extend",
                    Args::new([key.clone(), comment.clone()]),
                )
                .await?;
        } else {
            let new_1 = comment.clone();
            world
                .set(&world.get(&this, "ca").await?, "comment", new_1)
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedKeyMap._yaml_add_eol_comment`
fn commented_key_map_yaml_add_eol_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let comment = locals.take("comment");
        let key = locals.take("key");
        world
            .call(
                &this,
                "_yaml_add_comment",
                Args::new([comment.clone()]).with("key", key.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedKeyMap._yaml_get_columnX`
fn commented_key_map_yaml_get_column_x(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        world
            .get(
                &item(
                    world,
                    &item(world, &world.get(&this, "ca.items").await?, &key).await?,
                    &Val::Int(0),
                )
                .await?,
                "start_mark.column",
            )
            .await
    })
}

/// `ruamel.yaml.comments:CommentedKeyMap._yaml_get_column`
fn commented_key_map_yaml_get_column(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let mut column = Val::None;
        let mut sel_idx = Val::None;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                op(world, Op::Sub, &key, &Val::Int(1)).await?,
                op(world, Op::Add, &key, &Val::Int(1)).await?,
            ]),
        )
        .await?;
        let pre = part_1;
        let post = part_2;
        if contains(world, &world.get(&this, "ca.items").await?, &pre).await? {
            sel_idx = pre.clone();
        } else if contains(world, &world.get(&this, "ca.items").await?, &post).await? {
            sel_idx = post.clone();
        } else {
            let mut each_3 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([this.clone()])).await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let row_idx = part_5;
                let _k1 = part_6;
                if ordered(world, &row_idx, &key, std::cmp::Ordering::is_ge).await? {
                    break;
                }
                if !contains(world, &world.get(&this, "ca.items").await?, &row_idx).await? {
                    continue;
                }
                sel_idx = row_idx.clone();
            }
        }
        if !sel_idx.is_none() {
            column = world
                .call(&this, "_yaml_get_columnX", Args::new([sel_idx.clone()]))
                .await?;
        }
        Ok(column.clone())
    })
}

/// `ruamel.yaml.comments:CommentedKeyMap._yaml_get_pre_comment`
fn commented_key_map_yaml_get_pre_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let pre_comments = list(vec![]);
        if world.get(&this, "ca.comment").await?.is_none() {
            let new_1 = list(vec![Val::None, pre_comments.clone()]);
            world
                .set(&world.get(&this, "ca").await?, "comment", new_1)
                .await?;
        } else {
            let new_2 = pre_comments.clone();
            put_item(
                world,
                &world.get(&this, "ca.comment").await?,
                &Val::Int(1),
                new_2,
            )
            .await?;
        }
        Ok(pre_comments.clone())
    })
}

/// `ruamel.yaml.comments:CommentedSet.__init__`
fn commented_set_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut this = locals.take("self");
        let values = locals.take("values");
        world
            .set(
                &this,
                "odict",
                call(world, "ruamel.yaml.comments:ordereddict", Args::default()).await?,
            )
            .await?;
        world
            .call(
                &world.look_up("ruamel.yaml.comments:MutableSet").await?,
                "__init__",
                Args::new([this.clone()]),
            )
            .await?;
        if !values.is_none() {
            this = change(world, Op::Or, &this, &values).await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedSet._yaml_add_comment`
fn commented_set_yaml_add_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let comment = locals.take("comment");
        let key = locals.take("key");
        let value = locals.take("value");
        if !is_same(&key, &world.look_up("ruamel.yaml.comments:NotNone").await?) {
            world
                .call(
                    &this,
                    "yaml_key_comment_extend",
                    Args::new([key.clone(), comment.clone()]),
                )
                .await?;
            return Ok(Val::None);
        }
        if !is_same(
            &value,
            &world.look_up("ruamel.yaml.comments:NotNone").await?,
        ) {
            world
                .call(
                    &this,
                    "yaml_value_comment_extend",
                    Args::new([value.clone(), comment.clone()]),
                )
                .await?;
        } else {
            let new_1 = comment.clone();
            world
                .set(&world.get(&this, "ca").await?, "comment", new_1)
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedSet._yaml_add_eol_comment`
fn commented_set_yaml_add_eol_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let comment = locals.take("comment");
        let key = locals.take("key");
        world
            .call(
                &this,
                "_yaml_add_comment",
                Args::new([comment.clone()]).with("value", key.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedSet.add`
fn commented_set_add(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let value = locals.take("value");
        let new_1 = Val::None;
        put_item(world, &world.get(&this, "odict").await?, &value, new_1).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedSet.discard`
fn commented_set_discard(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let value = locals.take("value");
        remove_item(world, &world.get(&this, "odict").await?, &value).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedSet.__contains__`
fn commented_set_contains(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let x = locals.take("x");
        Ok(Val::Bool(
            contains(world, &world.get(&this, "odict").await?, &x).await?,
        ))
    })
}

/// `ruamel.yaml.comments:CommentedSet.__iter__`
fn commented_set_iter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut each_1 = Each::of(world, &world.get(&this, "odict").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let x = thing_2;
            locals.give(x.clone()).await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:CommentedSet.__len__`
fn commented_set_len(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:len",
            Args::new([world.get(&this, "odict").await?]),
        )
        .await
    })
}

/// `ruamel.yaml.comments:CommentedSet.__repr__`
fn commented_set_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("set(");
            shown_1 += &shown(
                world,
                &world
                    .call(&world.get(&this, "odict").await?, "keys", Args::default())
                    .await?,
                'r',
                "",
            )
            .await?;
            shown_1.push_str(")");
            Val::from(shown_1)
        })
    })
}

/// `ruamel.yaml.comments:TaggedScalar.__init__`
fn tagged_scalar_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let value = locals.take("value");
        let style = locals.take("style");
        let mut tag = locals.take("tag");
        world.set(&this, "value", value.clone()).await?;
        world.set(&this, "style", style.clone()).await?;
        if !tag.is_none() {
            if world
                .is_instance(&tag, &world.name("builtins:str")?)
                .await?
            {
                tag = call(
                    world,
                    "ruamel.yaml.comments:Tag",
                    Args::default().with("suffix", tag.clone()),
                )
                .await?;
            }
            world
                .call(&this, "yaml_set_ctag", Args::new([tag.clone()]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.comments:TaggedScalar.__str__`
fn tagged_scalar_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.get(&this, "value").await
    })
}

/// `ruamel.yaml.comments:TaggedScalar.count`
fn tagged_scalar_count(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let s = locals.take("s");
        let start = locals.take("start");
        let end = locals.take("end");
        world
            .call(
                &world.get(&this, "value").await?,
                "count",
                Args::new([s.clone(), start.clone(), end.clone()]),
            )
            .await
    })
}

/// `ruamel.yaml.comments:TaggedScalar.__getitem__`
fn tagged_scalar_getitem(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let pos = locals.take("pos");
        item(world, &world.get(&this, "value").await?, &pos).await
    })
}

/// `ruamel.yaml.comments:TaggedScalar.__repr__`
fn tagged_scalar_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("TaggedScalar(value=");
            shown_1 += &shown(world, &world.get(&this, "value").await?, 'r', "").await?;
            shown_1.push_str(", style=");
            shown_1 += &shown(world, &world.get(&this, "style").await?, 'r', "").await?;
            shown_1.push_str(", tag=");
            shown_1 += &shown(world, &world.get(&this, "tag").await?, 'r', "").await?;
            shown_1.push_str(")");
            Val::from(shown_1)
        })
    })
}

/// `ruamel.yaml.comments:dump_comments`
fn dump_comments(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let d = locals.take("d");
        let name = locals.take("name");
        let sep = locals.take("sep");
        let out = locals.take("out");
        if world.is_instance(&d, &world.name("builtins:dict")?).await?
            && world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([d.clone(), text("ca")]),
                    )
                    .await?,
                )
                .await?
        {
            if world.is_true(&name).await? {
                world
                    .call(
                        &out,
                        "write",
                        Args::new([{
                            let mut shown_1 = String::new();
                            shown_1 += &shown(world, &name, ' ', "").await?;
                            shown_1.push_str(" ");
                            shown_1 += &shown(
                                world,
                                &call(world, "builtins:type", Args::new([d.clone()])).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_1.push_str("\n");
                            Val::from(shown_1)
                        }]),
                    )
                    .await?;
            }
            world
                .call(
                    &out,
                    "write",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2 += &shown(world, &world.get(&d, "ca").await?, 'r', "").await?;
                        shown_2.push_str("\n");
                        Val::from(shown_2)
                    }]),
                )
                .await?;
            let mut each_3 = Each::of(world, &d).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let k = thing_4;
                call(
                    world,
                    "ruamel.yaml.comments:dump_comments",
                    Args::new([item(world, &d, &k).await?])
                        .with(
                            "name",
                            if world.is_true(&name).await? {
                                op(
                                    world,
                                    Op::Add,
                                    &op(world, Op::Add, &name, &sep).await?,
                                    &call(world, "builtins:str", Args::new([k.clone()])).await?,
                                )
                                .await?
                            } else {
                                k.clone()
                            },
                        )
                        .with("sep", sep.clone())
                        .with("out", out.clone()),
                )
                .await?;
            }
        } else if world.is_instance(&d, &world.name("builtins:list")?).await?
            && world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([d.clone(), text("ca")]),
                    )
                    .await?,
                )
                .await?
        {
            if world.is_true(&name).await? {
                world
                    .call(
                        &out,
                        "write",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5 += &shown(world, &name, ' ', "").await?;
                            shown_5.push_str(" ");
                            shown_5 += &shown(
                                world,
                                &call(world, "builtins:type", Args::new([d.clone()])).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_5.push_str("\n");
                            Val::from(shown_5)
                        }]),
                    )
                    .await?;
            }
            world
                .call(
                    &out,
                    "write",
                    Args::new([{
                        let mut shown_6 = String::new();
                        shown_6 += &shown(world, &world.get(&d, "ca").await?, 'r', "").await?;
                        shown_6.push_str("\n");
                        Val::from(shown_6)
                    }]),
                )
                .await?;
            let mut each_7 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([d.clone()])).await?,
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let [part_9, part_10] = unpack(world, &thing_8).await?;
                let idx = part_9;
                let k = part_10;
                call(
                    world,
                    "ruamel.yaml.comments:dump_comments",
                    Args::new([k.clone()])
                        .with(
                            "name",
                            if world.is_true(&name).await? {
                                op(
                                    world,
                                    Op::Add,
                                    &op(world, Op::Add, &name, &sep).await?,
                                    &call(world, "builtins:str", Args::new([idx.clone()])).await?,
                                )
                                .await?
                            } else {
                                call(world, "builtins:str", Args::new([idx.clone()])).await?
                            },
                        )
                        .with("sep", sep.clone())
                        .with("out", out.clone()),
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("ruamel.yaml.comments:IDX.__init__", idx_init),
    code!("ruamel.yaml.comments:IDX.__call__", idx_call),
    code!("ruamel.yaml.comments:IDX.__str__", idx_str),
    code!("ruamel.yaml.comments:Comment.__init__", comment_init),
    code!("ruamel.yaml.comments:Comment.__str__", comment_str),
    code!(
        "ruamel.yaml.comments:Comment._old__repr__",
        comment_old_repr
    ),
    code!("ruamel.yaml.comments:Comment.__repr__", comment_repr),
    code!("ruamel.yaml.comments:Comment.items", comment_items),
    code!("ruamel.yaml.comments:Comment.end", comment_end),
    code!(
        "ruamel.yaml.comments:Comment.end.setter",
        comment_end_setter
    ),
    code!("ruamel.yaml.comments:Comment.pre", comment_pre),
    code!(
        "ruamel.yaml.comments:Comment.pre.setter",
        comment_pre_setter
    ),
    code!("ruamel.yaml.comments:Comment.get", comment_get),
    code!("ruamel.yaml.comments:Comment.set", comment_set),
    code!(
        "ruamel.yaml.comments:Comment.__contains__",
        comment_contains
    ),
    code!("ruamel.yaml.comments:Format.__init__", format_init),
    code!(
        "ruamel.yaml.comments:Format.set_flow_style",
        format_set_flow_style
    ),
    code!(
        "ruamel.yaml.comments:Format.set_block_style",
        format_set_block_style
    ),
    code!("ruamel.yaml.comments:Format.flow_style", format_flow_style),
    code!("ruamel.yaml.comments:Format.__repr__", format_repr),
    code!("ruamel.yaml.comments:LineCol.__init__", line_col_init),
    code!(
        "ruamel.yaml.comments:LineCol.add_kv_line_col",
        line_col_add_kv_line_col
    ),
    code!("ruamel.yaml.comments:LineCol.key", line_col_key),
    code!("ruamel.yaml.comments:LineCol.value", line_col_value),
    code!("ruamel.yaml.comments:LineCol._kv", line_col_kv),
    code!("ruamel.yaml.comments:LineCol.item", line_col_item),
    code!(
        "ruamel.yaml.comments:LineCol.add_idx_line_col",
        line_col_add_idx_line_col
    ),
    code!("ruamel.yaml.comments:LineCol.__repr__", line_col_repr),
    code!("ruamel.yaml.comments:CommentedBase.ca", commented_base_ca),
    code!(
        "ruamel.yaml.comments:CommentedBase.yaml_end_comment_extend",
        commented_base_yaml_end_comment_extend
    ),
    code!(
        "ruamel.yaml.comments:CommentedBase.yaml_key_comment_extend",
        commented_base_yaml_key_comment_extend
    ),
    code!(
        "ruamel.yaml.comments:CommentedBase.yaml_value_comment_extend",
        commented_base_yaml_value_comment_extend
    ),
    code!(
        "ruamel.yaml.comments:CommentedBase.yaml_set_start_comment",
        commented_base_yaml_set_start_comment
    ),
    code!(
        "ruamel.yaml.comments:CommentedBase.yaml_set_comment_before_after_key",
        commented_base_yaml_set_comment_before_after_key
    ),
    code!("ruamel.yaml.comments:CommentedBase.fa", commented_base_fa),
    code!(
        "ruamel.yaml.comments:CommentedBase.yaml_add_eol_comment",
        commented_base_yaml_add_eol_comment
    ),
    code!("ruamel.yaml.comments:CommentedBase.lc", commented_base_lc),
    code!(
        "ruamel.yaml.comments:CommentedBase._yaml_set_line_col",
        commented_base_yaml_set_line_col
    ),
    code!(
        "ruamel.yaml.comments:CommentedBase._yaml_set_kv_line_col",
        commented_base_yaml_set_kv_line_col
    ),
    code!(
        "ruamel.yaml.comments:CommentedBase._yaml_set_idx_line_col",
        commented_base_yaml_set_idx_line_col
    ),
    code!(
        "ruamel.yaml.comments:CommentedBase.anchor",
        commented_base_anchor
    ),
    code!(
        "ruamel.yaml.comments:CommentedBase.yaml_anchor",
        commented_base_yaml_anchor
    ),
    code!(
        "ruamel.yaml.comments:CommentedBase.yaml_set_anchor",
        commented_base_yaml_set_anchor
    ),
    code!("ruamel.yaml.comments:CommentedBase.tag", commented_base_tag),
    code!(
        "ruamel.yaml.comments:CommentedBase.yaml_set_ctag",
        commented_base_yaml_set_ctag
    ),
    code!(
        "ruamel.yaml.comments:CommentedBase.copy_attributes",
        commented_base_copy_attributes
    ),
    code!(
        "ruamel.yaml.comments:CommentedBase._yaml_add_eol_comment",
        commented_base_yaml_add_eol_comment_2
    ),
    code!(
        "ruamel.yaml.comments:CommentedBase._yaml_get_pre_comment",
        commented_base_yaml_get_pre_comment
    ),
    code!(
        "ruamel.yaml.comments:CommentedBase._yaml_get_column",
        commented_base_yaml_get_column
    ),
    code!(
        "ruamel.yaml.comments:CommentedSeq.__init__",
        commented_seq_init
    ),
    code!(
        "ruamel.yaml.comments:CommentedSeq.__getsingleitem__",
        commented_seq_getsingleitem
    ),
    code!(
        "ruamel.yaml.comments:CommentedSeq.__setsingleitem__",
        commented_seq_setsingleitem
    ),
    code!(
        "ruamel.yaml.comments:CommentedSeq.__delsingleitem__",
        commented_seq_delsingleitem
    ),
    code!(
        "ruamel.yaml.comments:CommentedSeq.__len__",
        commented_seq_len
    ),
    code!(
        "ruamel.yaml.comments:CommentedSeq.insert",
        commented_seq_insert
    ),
    code!(
        "ruamel.yaml.comments:CommentedSeq.extend",
        commented_seq_extend
    ),
    code!("ruamel.yaml.comments:CommentedSeq.__eq__", commented_seq_eq),
    code!(
        "ruamel.yaml.comments:CommentedSeq._yaml_add_comment",
        commented_seq_yaml_add_comment
    ),
    code!(
        "ruamel.yaml.comments:CommentedSeq._yaml_add_eol_comment",
        commented_seq_yaml_add_eol_comment
    ),
    code!(
        "ruamel.yaml.comments:CommentedSeq._yaml_get_columnX",
        commented_seq_yaml_get_column_x
    ),
    code!(
        "ruamel.yaml.comments:CommentedSeq._yaml_get_column",
        commented_seq_yaml_get_column
    ),
    code!(
        "ruamel.yaml.comments:CommentedSeq._yaml_get_pre_comment",
        commented_seq_yaml_get_pre_comment
    ),
    code!(
        "ruamel.yaml.comments:CommentedSeq._yaml_clear_pre_comment",
        commented_seq_yaml_clear_pre_comment
    ),
    code!(
        "ruamel.yaml.comments:CommentedSeq.__deepcopy__",
        commented_seq_deepcopy
    ),
    code!(
        "ruamel.yaml.comments:CommentedSeq.__add__",
        commented_seq_add
    ),
    code!("ruamel.yaml.comments:CommentedSeq.sort", commented_seq_sort),
    code!(
        "ruamel.yaml.comments:CommentedSeq.__repr__",
        commented_seq_repr
    ),
    code!(
        "ruamel.yaml.comments:CommentedKeySeq._yaml_add_comment",
        commented_key_seq_yaml_add_comment
    ),
    code!(
        "ruamel.yaml.comments:CommentedKeySeq._yaml_add_eol_comment",
        commented_key_seq_yaml_add_eol_comment
    ),
    code!(
        "ruamel.yaml.comments:CommentedKeySeq._yaml_get_columnX",
        commented_key_seq_yaml_get_column_x
    ),
    code!(
        "ruamel.yaml.comments:CommentedKeySeq._yaml_get_column",
        commented_key_seq_yaml_get_column
    ),
    code!(
        "ruamel.yaml.comments:CommentedKeySeq._yaml_get_pre_comment",
        commented_key_seq_yaml_get_pre_comment
    ),
    code!(
        "ruamel.yaml.comments:CommentedKeySeq._yaml_clear_pre_comment",
        commented_key_seq_yaml_clear_pre_comment
    ),
    code!(
        "ruamel.yaml.comments:CommentedMapView.__init__",
        commented_map_view_init
    ),
    code!(
        "ruamel.yaml.comments:CommentedMapView.__len__",
        commented_map_view_len
    ),
    code!(
        "ruamel.yaml.comments:CommentedMapKeysView._from_iterable",
        commented_map_keys_view_from_iterable
    ),
    code!(
        "ruamel.yaml.comments:CommentedMapKeysView.__contains__",
        commented_map_keys_view_contains
    ),
    code!(
        "ruamel.yaml.comments:CommentedMapKeysView.__iter__",
        commented_map_keys_view_iter
    ),
    code!(
        "ruamel.yaml.comments:CommentedMapItemsView._from_iterable",
        commented_map_items_view_from_iterable
    ),
    code!(
        "ruamel.yaml.comments:CommentedMapItemsView.__contains__",
        commented_map_items_view_contains
    ),
    code!(
        "ruamel.yaml.comments:CommentedMapItemsView.__iter__",
        commented_map_items_view_iter
    ),
    code!(
        "ruamel.yaml.comments:CommentedMapValuesView.__contains__",
        commented_map_values_view_contains
    ),
    code!(
        "ruamel.yaml.comments:CommentedMapValuesView.__iter__",
        commented_map_values_view_iter
    ),
    code!(
        "ruamel.yaml.comments:CommentedMap.__init__",
        commented_map_init
    ),
    code!(
        "ruamel.yaml.comments:CommentedMap._yaml_add_comment",
        commented_map_yaml_add_comment
    ),
    code!(
        "ruamel.yaml.comments:CommentedMap._yaml_add_eol_comment",
        commented_map_yaml_add_eol_comment
    ),
    code!(
        "ruamel.yaml.comments:CommentedMap._yaml_get_columnX",
        commented_map_yaml_get_column_x
    ),
    code!(
        "ruamel.yaml.comments:CommentedMap._yaml_get_column",
        commented_map_yaml_get_column
    ),
    code!(
        "ruamel.yaml.comments:CommentedMap._yaml_get_pre_comment",
        commented_map_yaml_get_pre_comment
    ),
    code!(
        "ruamel.yaml.comments:CommentedMap._yaml_clear_pre_comment",
        commented_map_yaml_clear_pre_comment
    ),
    code!(
        "ruamel.yaml.comments:CommentedMap.update",
        commented_map_update
    ),
    code!(
        "ruamel.yaml.comments:CommentedMap.insert",
        commented_map_insert
    ),
    code!(
        "ruamel.yaml.comments:CommentedMap.mlget",
        commented_map_mlget
    ),
    code!(
        "ruamel.yaml.comments:CommentedMap.__getitem__",
        commented_map_getitem
    ),
    code!(
        "ruamel.yaml.comments:CommentedMap.__setitem__",
        commented_map_setitem
    ),
    code!(
        "ruamel.yaml.comments:CommentedMap._unmerged_contains",
        commented_map_unmerged_contains
    ),
    code!(
        "ruamel.yaml.comments:CommentedMap.__contains__",
        commented_map_contains
    ),
    code!("ruamel.yaml.comments:CommentedMap.get", commented_map_get),
    code!(
        "ruamel.yaml.comments:CommentedMap.__repr__",
        commented_map_repr
    ),
    code!(
        "ruamel.yaml.comments:CommentedMap.non_merged_items",
        commented_map_non_merged_items
    ),
    code!(
        "ruamel.yaml.comments:CommentedMap.__delitem__",
        commented_map_delitem
    ),
    code!(
        "ruamel.yaml.comments:CommentedMap.__iter__",
        commented_map_iter
    ),
    code!("ruamel.yaml.comments:CommentedMap.pop", commented_map_pop),
    code!(
        "ruamel.yaml.comments:CommentedMap._keys",
        commented_map_keys
    ),
    code!(
        "ruamel.yaml.comments:CommentedMap.__len__",
        commented_map_len
    ),
    code!("ruamel.yaml.comments:CommentedMap.__eq__", commented_map_eq),
    code!(
        "ruamel.yaml.comments:CommentedMap.keys",
        commented_map_keys_2
    ),
    code!(
        "ruamel.yaml.comments:CommentedMap.values",
        commented_map_values
    ),
    code!(
        "ruamel.yaml.comments:CommentedMap._items",
        commented_map_items
    ),
    code!(
        "ruamel.yaml.comments:CommentedMap.items",
        commented_map_items_2
    ),
    code!(
        "ruamel.yaml.comments:CommentedMap.merge",
        commented_map_merge
    ),
    code!("ruamel.yaml.comments:CommentedMap.copy", commented_map_copy),
    code!(
        "ruamel.yaml.comments:CommentedMap.add_referent",
        commented_map_add_referent
    ),
    code!(
        "ruamel.yaml.comments:CommentedMap.add_yaml_merge",
        commented_map_add_yaml_merge
    ),
    code!(
        "ruamel.yaml.comments:CommentedMap.update_key_value",
        commented_map_update_key_value
    ),
    code!(
        "ruamel.yaml.comments:CommentedMap.__deepcopy__",
        commented_map_deepcopy
    ),
    code!("ruamel.yaml.comments:raise_immutable", raise_immutable),
    code!(
        "ruamel.yaml.comments:CommentedKeyMap.__init__",
        commented_key_map_init
    ),
    code!(
        "ruamel.yaml.comments:CommentedKeyMap.__getitem__",
        commented_key_map_getitem
    ),
    code!(
        "ruamel.yaml.comments:CommentedKeyMap.__iter__",
        commented_key_map_iter
    ),
    code!(
        "ruamel.yaml.comments:CommentedKeyMap.__len__",
        commented_key_map_len
    ),
    code!(
        "ruamel.yaml.comments:CommentedKeyMap.__hash__",
        commented_key_map_hash
    ),
    code!(
        "ruamel.yaml.comments:CommentedKeyMap.__repr__",
        commented_key_map_repr
    ),
    code!(
        "ruamel.yaml.comments:CommentedKeyMap.fromkeys",
        commented_key_map_fromkeys
    ),
    code!(
        "ruamel.yaml.comments:CommentedKeyMap._yaml_add_comment",
        commented_key_map_yaml_add_comment
    ),
    code!(
        "ruamel.yaml.comments:CommentedKeyMap._yaml_add_eol_comment",
        commented_key_map_yaml_add_eol_comment
    ),
    code!(
        "ruamel.yaml.comments:CommentedKeyMap._yaml_get_columnX",
        commented_key_map_yaml_get_column_x
    ),
    code!(
        "ruamel.yaml.comments:CommentedKeyMap._yaml_get_column",
        commented_key_map_yaml_get_column
    ),
    code!(
        "ruamel.yaml.comments:CommentedKeyMap._yaml_get_pre_comment",
        commented_key_map_yaml_get_pre_comment
    ),
    code!(
        "ruamel.yaml.comments:CommentedSet.__init__",
        commented_set_init
    ),
    code!(
        "ruamel.yaml.comments:CommentedSet._yaml_add_comment",
        commented_set_yaml_add_comment
    ),
    code!(
        "ruamel.yaml.comments:CommentedSet._yaml_add_eol_comment",
        commented_set_yaml_add_eol_comment
    ),
    code!("ruamel.yaml.comments:CommentedSet.add", commented_set_add),
    code!(
        "ruamel.yaml.comments:CommentedSet.discard",
        commented_set_discard
    ),
    code!(
        "ruamel.yaml.comments:CommentedSet.__contains__",
        commented_set_contains
    ),
    code!(
        "ruamel.yaml.comments:CommentedSet.__iter__",
        commented_set_iter
    ),
    code!(
        "ruamel.yaml.comments:CommentedSet.__len__",
        commented_set_len
    ),
    code!(
        "ruamel.yaml.comments:CommentedSet.__repr__",
        commented_set_repr
    ),
    code!(
        "ruamel.yaml.comments:TaggedScalar.__init__",
        tagged_scalar_init
    ),
    code!(
        "ruamel.yaml.comments:TaggedScalar.__str__",
        tagged_scalar_str
    ),
    code!(
        "ruamel.yaml.comments:TaggedScalar.count",
        tagged_scalar_count
    ),
    code!(
        "ruamel.yaml.comments:TaggedScalar.__getitem__",
        tagged_scalar_getitem
    ),
    code!(
        "ruamel.yaml.comments:TaggedScalar.__repr__",
        tagged_scalar_repr
    ),
    code!("ruamel.yaml.comments:dump_comments", dump_comments),
];
