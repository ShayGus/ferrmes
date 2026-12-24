//! `utils.files` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `utils.files:_is_contended_windows_replace_error`
fn is_contended_windows_replace_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        Ok({
            let first_1 = world.look_up("utils.files:_IS_WINDOWS").await?;
            if world.is_true(&first_1).await? {
                Val::Bool(
                    contains(
                        world,
                        &world
                            .look_up("utils.files:_WINDOWS_CONTENDED_REPLACE_ERRORS")
                            .await?,
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([exc.clone(), text("winerror"), Val::None]),
                        )
                        .await?,
                    )
                    .await?,
                )
            } else {
                first_1
            }
        })
    })
}

/// `utils.files:_replace_retry_delay`
fn replace_retry_delay(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let attempt = locals.take("attempt");
        let delay = call(
            world,
            "builtins:min",
            Args::new([
                op(
                    world,
                    Op::Mul,
                    &world
                        .look_up("utils.files:_REPLACE_RETRY_BASE_DELAY_S")
                        .await?,
                    &op(
                        world,
                        Op::Pow,
                        &Val::Int(2),
                        &op(world, Op::Sub, &attempt, &Val::Int(1)).await?,
                    )
                    .await?,
                )
                .await?,
                world
                    .look_up("utils.files:_REPLACE_RETRY_MAX_DELAY_S")
                    .await?,
            ]),
        )
        .await?;
        op(
            world,
            Op::Add,
            &delay,
            &world
                .call(
                    &call(world, "random:SystemRandom", Args::default()).await?,
                    "uniform",
                    Args::new([
                        Val::Int(0),
                        op(world, Op::Mul, &Val::Float(0.5), &delay).await?,
                    ]),
                )
                .await?,
        )
        .await
    })
}

/// `utils.files:_rewrite_in_place`
fn rewrite_in_place(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tmp_str = locals.take("tmp_str");
        let real_path = locals.take("real_path");
        let mut data = Val::None;
        let scope_1 = call(
            world,
            "builtins:open",
            Args::new([tmp_str.clone(), text("rb")]),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let src = entered_3;
            data = world.call(&src, "read", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let fd = call(
            world,
            "os:open",
            Args::new([
                real_path.clone(),
                op(
                    world,
                    Op::Or,
                    &world.look_up("os:O_WRONLY").await?,
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([world.look_up("os").await?, text("O_BINARY"), Val::Int(0)]),
                    )
                    .await?,
                )
                .await?,
            ]),
        )
        .await?;
        let done_4 = block(async {
            let mut written = Val::Int(0);
            while ordered(
                world,
                &written,
                &call(world, "builtins:len", Args::new([data.clone()])).await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                written = change(
                    world,
                    Op::Add,
                    &written,
                    &call(
                        world,
                        "os:write",
                        Args::new([
                            fd.clone(),
                            item(
                                world,
                                &data,
                                &slice(world, written.clone(), Val::None, Val::None).await?,
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                )
                .await?;
            }
            call(
                world,
                "os:ftruncate",
                Args::new([
                    fd.clone(),
                    call(world, "builtins:len", Args::new([data.clone()])).await?,
                ]),
            )
            .await?;
            let scope_5 = call(
                world,
                "utils.files:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_5).await?;
            let done_6 = block(async {
                call(world, "os:fsync", Args::new([fd.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_5, done_6).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        let end_7 = block(async {
            call(world, "os:close", Args::new([fd.clone()])).await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_7 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(world, "os:unlink", Args::new([tmp_str.clone()])).await?;
        Ok(Val::None)
    })
}

/// `utils.files:_copy_fallback`
fn copy_fallback(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tmp_str = locals.take("tmp_str");
        let real_path = locals.take("real_path");
        call(
            world,
            "shutil:copyfile",
            Args::new([tmp_str.clone(), real_path.clone()]),
        )
        .await?;
        let scope_1 = call(
            world,
            "utils.files:suppress",
            Args::new([world.name("builtins:OSError")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "shutil:copystat",
                Args::new([tmp_str.clone(), real_path.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let scope_3 = call(
            world,
            "utils.files:suppress",
            Args::new([world.name("builtins:OSError")?]),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            let scope_5 = call(
                world,
                "builtins:open",
                Args::new([real_path.clone(), text("rb")]),
            )
            .await?;
            let entered_7 = enter(world, &scope_5).await?;
            let done_6 = block(async {
                let f = entered_7;
                call(
                    world,
                    "os:fsync",
                    Args::new([world.call(&f, "fileno", Args::default()).await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_5, done_6).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(world, "os:unlink", Args::new([tmp_str.clone()])).await?;
        Ok(Val::None)
    })
}

/// `utils.files:atomic_yaml_write`
fn atomic_yaml_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut path = locals.take("path");
        let data = locals.shared("data");
        let default_flow_style = locals.shared("default_flow_style");
        let sort_keys = locals.shared("sort_keys");
        let extra_content = locals.shared("extra_content");
        let create_mode = locals.take("create_mode");
        path = call(world, "utils.files:Path", Args::new([path.clone()])).await?;
        let write = world.closure(
            "utils.files:atomic_yaml_write.<locals>._write",
            &[],
            atomic_yaml_write_write,
            vec![Param {
                name: "f",
                kind: "",
                default: None,
            }],
            &[
                ("data", &data),
                ("default_flow_style", &default_flow_style),
                ("extra_content", &extra_content),
                ("sort_keys", &sort_keys),
            ],
        );
        call(
            world,
            "utils.files:_atomic_write",
            Args::new([path.clone(), write.clone()])
                .with("prefix", {
                    let mut shown_1 = String::new();
                    shown_1.push_str(".");
                    shown_1 += &shown(world, &world.get(&path, "stem").await?, ' ', "").await?;
                    shown_1.push_str("_");
                    Val::from(shown_1)
                })
                .with(
                    "mode",
                    call(
                        world,
                        "utils.files:_mode_for_write",
                        Args::new([path.clone(), create_mode.clone()]),
                    )
                    .await?,
                ),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `utils.files:atomic_yaml_write.<locals>._write`
fn atomic_yaml_write_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let f = locals.take("f");
        let data = locals.shared("data");
        let default_flow_style = locals.shared("default_flow_style");
        let extra_content = locals.shared("extra_content");
        let sort_keys = locals.shared("sort_keys");
        world
            .call(
                &world.look_up("utils.files:yaml").await?,
                "safe_dump",
                Args::new([data.get(), f.clone()])
                    .with("default_flow_style", default_flow_style.get())
                    .with("sort_keys", sort_keys.get()),
            )
            .await?;
        if world.is_true(&extra_content.get()).await? {
            world
                .call(&f, "write", Args::new([extra_content.get()]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `utils.files:_roundtrip_load`
fn roundtrip_load(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let commentedmap = world.look_up("ruamel.yaml.comments:CommentedMap").await?;
        let yaml_rt = world
            .call(
                &world.look_up("utils.files:yaml").await?,
                "roundtrip_yaml",
                Args::default(),
            )
            .await?;
        let data = if world
            .is_true(&world.call(&path, "exists", Args::default()).await?)
            .await?
        {
            world
                .call(
                    &yaml_rt,
                    "load",
                    Args::new([world
                        .call(
                            &path,
                            "read_text",
                            Args::default().with("encoding", text("utf-8")),
                        )
                        .await?]),
                )
                .await?
        } else {
            Val::None
        };
        Ok(Val::tuple([
            yaml_rt.clone(),
            if world.is_instance(&data, &commentedmap).await? {
                data.clone()
            } else {
                world
                    .call(
                        &commentedmap,
                        "__call__",
                        Args::new([{
                            let first_1 = data.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                NewDict::default().done()
                            }
                        }]),
                    )
                    .await?
            },
        ]))
    })
}

/// `utils.files:_entry_tail`
fn entry_tail(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut container = locals.take("container");
        let mut key = locals.take("key");
        let mut value = item(world, &container, &key).await?;
        while world
            .is_instance(
                &value,
                &Val::tuple([world.name("builtins:dict")?, world.name("builtins:list")?]),
            )
            .await?
            && world.is_true(&value).await?
            && world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([value.clone(), text("ca")]),
                    )
                    .await?,
                )
                .await?
        {
            let [part_1, part_2] = unpack(
                world,
                &Val::tuple([
                    value.clone(),
                    if world
                        .is_instance(&value, &world.name("builtins:dict")?)
                        .await?
                    {
                        call(
                            world,
                            "builtins:next",
                            Args::new([call(
                                world,
                                "builtins:reversed",
                                Args::new([value.clone()]),
                            )
                            .await?]),
                        )
                        .await?
                    } else {
                        op(
                            world,
                            Op::Sub,
                            &call(world, "builtins:len", Args::new([value.clone()])).await?,
                            &Val::Int(1),
                        )
                        .await?
                    },
                ]),
            )
            .await?;
            container = part_1;
            key = part_2;
            value = item(world, &container, &key).await?;
        }
        Ok(Val::tuple([
            container.clone(),
            key.clone(),
            if world
                .is_instance(&container, &world.name("builtins:dict")?)
                .await?
            {
                Val::Int(2)
            } else {
                Val::Int(0)
            },
        ]))
    })
}

/// `utils.files:_take_following`
fn take_following(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let container = locals.take("container");
        let key = locals.take("key");
        let [part_1, part_2, part_3] = unpack(
            world,
            &call(
                world,
                "utils.files:_entry_tail",
                Args::new([container.clone(), key.clone()]),
            )
            .await?,
        )
        .await?;
        let node = part_1;
        let k = part_2;
        let slot = part_3;
        let slots = world
            .call(
                &world.get(&node, "ca.items").await?,
                "get",
                Args::new([k.clone()]),
            )
            .await?;
        let token = if world.is_true(&slots).await? {
            item(world, &slots, &slot).await?
        } else {
            Val::None
        };
        if token.is_none() {
            return Ok(text(""));
        }
        let [part_4, part_5, part_6] = unpack(
            world,
            &world
                .call(
                    &world.get(&token, "value").await?,
                    "partition",
                    Args::new([text("\n")]),
                )
                .await?,
        )
        .await?;
        let own = part_4;
        let _unused = part_5;
        let rest = part_6;
        if world.is_true(&rest).await? {
            if world
                .is_true(&world.call(&own, "strip", Args::default()).await?)
                .await?
            {
                world
                    .set(
                        &token,
                        "value",
                        op(world, Op::Add, &own, &text("\n")).await?,
                    )
                    .await?;
            } else {
                put_item(world, &slots, &slot, Val::None).await?;
                let leaf = item(world, &node, &k).await?;
                if world
                    .is_true(
                        &call(
                            world,
                            "builtins:hasattr",
                            Args::new([leaf.clone(), text("ca")]),
                        )
                        .await?,
                    )
                    .await?
                    && world
                        .is_true(&world.get(&leaf, "ca.comment").await?)
                        .await?
                    && (is_same(
                        &item(world, &world.get(&leaf, "ca.comment").await?, &Val::Int(0)).await?,
                        &token,
                    ))
                {
                    let new_7 = Val::None;
                    put_item(
                        world,
                        &world.get(&leaf, "ca.comment").await?,
                        &Val::Int(0),
                        new_7,
                    )
                    .await?;
                }
            }
        }
        Ok(rest.clone())
    })
}

/// `utils.files:_give_following`
fn give_following(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let container = locals.take("container");
        let key = locals.take("key");
        let rest = locals.take("rest");
        if !world.is_true(&rest).await? {
            return Ok(Val::None);
        }
        let commentmark = world.look_up("ruamel.yaml.error:CommentMark").await?;
        let commenttoken = world.look_up("ruamel.yaml.tokens:CommentToken").await?;
        let [part_1, part_2, part_3] = unpack(
            world,
            &call(
                world,
                "utils.files:_entry_tail",
                Args::new([container.clone(), key.clone()]),
            )
            .await?,
        )
        .await?;
        let node = part_1;
        let k = part_2;
        let slot = part_3;
        let slots = world
            .call(
                &world.get(&node, "ca.items").await?,
                "setdefault",
                Args::new([
                    k.clone(),
                    list(vec![Val::None, Val::None, Val::None, Val::None]),
                ]),
            )
            .await?;
        let token = item(world, &slots, &slot).await?;
        if token.is_none() {
            put_item(
                world,
                &slots,
                &slot,
                world
                    .call(
                        &commenttoken,
                        "__call__",
                        Args::new([
                            op(world, Op::Add, &text("\n"), &rest).await?,
                            world
                                .call(&commentmark, "__call__", Args::new([Val::Int(0)]))
                                .await?,
                            Val::None,
                        ]),
                    )
                    .await?,
            )
            .await?;
        } else {
            world
                .set(
                    &token,
                    "value",
                    op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Add,
                            &world.get(&token, "value").await?,
                            &if world
                                .is_true(
                                    &world
                                        .call(
                                            &world.get(&token, "value").await?,
                                            "endswith",
                                            Args::new([text("\n")]),
                                        )
                                        .await?,
                                )
                                .await?
                            {
                                text("")
                            } else {
                                text("\n")
                            },
                        )
                        .await?,
                        &rest,
                    )
                    .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `utils.files:_rt_remove`
fn rt_remove(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let container = locals.take("container");
        let key = locals.take("key");
        let rest = call(
            world,
            "utils.files:_take_following",
            Args::new([container.clone(), key.clone()]),
        )
        .await?;
        let keys = if world
            .is_instance(&container, &world.name("builtins:dict")?)
            .await?
        {
            call(world, "builtins:list", Args::new([container.clone()])).await?
        } else {
            call(
                world,
                "builtins:list",
                Args::new([call(
                    world,
                    "builtins:range",
                    Args::new([call(world, "builtins:len", Args::new([container.clone()])).await?]),
                )
                .await?]),
            )
            .await?
        };
        let idx = world.call(&keys, "index", Args::new([key.clone()])).await?;
        remove_item(world, &container, &key).await?;
        if world
            .is_instance(&container, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(
                    &world.get(&container, "ca.items").await?,
                    "pop",
                    Args::new([key.clone(), Val::None]),
                )
                .await?;
        }
        if !world.is_true(&rest).await? {
            return Ok(text(""));
        }
        if ordered(world, &idx, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
            call(
                world,
                "utils.files:_give_following",
                Args::new([
                    container.clone(),
                    item(world, &keys, &op(world, Op::Sub, &idx, &Val::Int(1)).await?).await?,
                    rest.clone(),
                ]),
            )
            .await?;
            return Ok(text(""));
        }
        if world.is_true(&container).await?
            && world
                .is_instance(&container, &world.name("builtins:dict")?)
                .await?
        {
            let commentmark = world.look_up("ruamel.yaml.error:CommentMark").await?;
            let commenttoken = world.look_up("ruamel.yaml.tokens:CommentToken").await?;
            let nxt = call(
                world,
                "builtins:next",
                Args::new([call(world, "builtins:iter", Args::new([container.clone()])).await?]),
            )
            .await?;
            let slots = world
                .call(
                    &world.get(&container, "ca.items").await?,
                    "setdefault",
                    Args::new([
                        nxt.clone(),
                        list(vec![Val::None, Val::None, Val::None, Val::None]),
                    ]),
                )
                .await?;
            put_item(
                world,
                &slots,
                &Val::Int(1),
                op(
                    world,
                    Op::Add,
                    &list(vec![
                        world
                            .call(
                                &commenttoken,
                                "__call__",
                                Args::new([
                                    rest.clone(),
                                    world
                                        .call(&commentmark, "__call__", Args::new([Val::Int(0)]))
                                        .await?,
                                    Val::None,
                                ]),
                            )
                            .await?,
                    ]),
                    &{
                        let first_1 = item(world, &slots, &Val::Int(1)).await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            list(vec![])
                        }
                    },
                )
                .await?,
            )
            .await?;
            return Ok(text(""));
        }
        Ok(rest.clone())
    })
}

/// `utils.files:_rt_assign`
fn rt_assign(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let container = locals.take("container");
        let key = locals.take("key");
        let mut value = locals.take("value");
        let mut rest = Val::None;
        if (contains(world, &container, &key).await?)
            || world
                .is_instance(&container, &world.name("builtins:list")?)
                .await?
        {
            rest = call(
                world,
                "utils.files:_take_following",
                Args::new([container.clone(), key.clone()]),
            )
            .await?;
        } else if world.is_true(&container).await? {
            rest = call(
                world,
                "utils.files:_take_following",
                Args::new([
                    container.clone(),
                    call(
                        world,
                        "builtins:next",
                        Args::new([call(
                            world,
                            "builtins:reversed",
                            Args::new([container.clone()]),
                        )
                        .await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
        } else {
            rest = text("");
        }
        if world
            .is_instance(
                &value,
                &Val::tuple([world.name("builtins:dict")?, world.name("builtins:list")?]),
            )
            .await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([value.clone(), text("ca")]),
                    )
                    .await?,
                )
                .await?)
        {
            value = call(world, "utils.files:_rt_value", Args::new([value.clone()])).await?;
        }
        put_item(world, &container, &key, value.clone()).await?;
        call(
            world,
            "utils.files:_give_following",
            Args::new([container.clone(), key.clone(), rest.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `utils.files:_same_yaml_data`
fn same_yaml_data(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let a = locals.take("a");
        let b = locals.take("b");
        let taggedscalar = world.look_up("ruamel.yaml.comments:TaggedScalar").await?;
        if world.is_instance(&a, &world.name("builtins:dict")?).await?
            && world.is_instance(&b, &world.name("builtins:dict")?).await?
        {
            return Ok({
                let first_5 = Val::Bool(
                    equal(
                        world,
                        &world.call(&a, "keys", Args::default()).await?,
                        &world.call(&b, "keys", Args::default()).await?,
                    )
                    .await?,
                );
                if world.is_true(&first_5).await? {
                    Val::Bool({
                        let mut found_1 = true;
                        let mut each_3 = Each::of(world, &a).await?;
                        'search_2: while let Some(thing_4) = each_3.next(world).await? {
                            let k = thing_4;
                            if !(world
                                .is_true(
                                    &call(
                                        world,
                                        "utils.files:_same_yaml_data",
                                        Args::new([
                                            item(world, &a, &k).await?,
                                            item(world, &b, &k).await?,
                                        ]),
                                    )
                                    .await?,
                                )
                                .await?)
                            {
                                found_1 = false;
                                break 'search_2;
                            }
                        }
                        found_1
                    })
                } else {
                    first_5
                }
            });
        }
        if world
            .is_instance(
                &a,
                &Val::tuple([world.name("builtins:list")?, world.name("builtins:tuple")?]),
            )
            .await?
            && world
                .is_instance(
                    &b,
                    &Val::tuple([world.name("builtins:list")?, world.name("builtins:tuple")?]),
                )
                .await?
        {
            return Ok({
                let first_6 = Val::Bool(
                    equal(
                        world,
                        &call(world, "builtins:len", Args::new([a.clone()])).await?,
                        &call(world, "builtins:len", Args::new([b.clone()])).await?,
                    )
                    .await?,
                );
                if world.is_true(&first_6).await? {
                    call(
                        world,
                        "builtins:all",
                        Args::new([call(
                            world,
                            "builtins:map",
                            Args::new([
                                world.look_up("utils.files:_same_yaml_data").await?,
                                a.clone(),
                                b.clone(),
                            ]),
                        )
                        .await?]),
                    )
                    .await?
                } else {
                    first_6
                }
            });
        }
        if world.is_instance(&a, &taggedscalar).await?
            && world.is_instance(&b, &taggedscalar).await?
        {
            return Ok(Val::Bool(
                (equal(
                    world,
                    &call(
                        world,
                        "builtins:str",
                        Args::new([world.get(&a, "tag").await?]),
                    )
                    .await?,
                    &call(
                        world,
                        "builtins:str",
                        Args::new([world.get(&b, "tag").await?]),
                    )
                    .await?,
                )
                .await?)
                    && (equal(
                        world,
                        &world.get(&a, "value").await?,
                        &world.get(&b, "value").await?,
                    )
                    .await?),
            ));
        }
        if world
            .is_instance(&a, &world.name("builtins:float")?)
            .await?
            && world
                .is_instance(&b, &world.name("builtins:float")?)
                .await?
            && (!equal(world, &a, &a).await?)
            && (!equal(world, &b, &b).await?)
        {
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool(
            (equal(world, &a, &b).await?)
                && (is_same(
                    &Val::Bool(world.is_instance(&a, &world.name("builtins:bool")?).await?),
                    &Val::Bool(world.is_instance(&b, &world.name("builtins:bool")?).await?),
                )),
        ))
    })
}

/// `utils.files:_reads_back_as`
fn reads_back_as(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let config = locals.take("config");
        let scope_1 = call(
            world,
            "utils.files:suppress",
            Args::new([world
                .get(&world.look_up("utils.files:yaml").await?, "YAMLError")
                .await?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world
                .is_true(
                    &call(
                        world,
                        "utils.files:_same_yaml_data",
                        Args::new([
                            {
                                let first_3 = world
                                    .call(
                                        &world.look_up("utils.files:yaml").await?,
                                        "safe_load",
                                        Args::new([text_.clone()]),
                                    )
                                    .await?;
                                if world.is_true(&first_3).await? {
                                    first_3
                                } else {
                                    NewDict::default().done()
                                }
                            },
                            config.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?
            {
                return Ok(Flow::Return(Val::Bool(true)));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "utils.files:_same_yaml_data",
            Args::new([
                {
                    let first_4 = world
                        .call(
                            &world
                                .call(
                                    &world.look_up("utils.files:yaml").await?,
                                    "roundtrip_yaml",
                                    Args::default(),
                                )
                                .await?,
                            "load",
                            Args::new([text_.clone()]),
                        )
                        .await?;
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        NewDict::default().done()
                    }
                },
                config.clone(),
            ]),
        )
        .await
    })
}

/// `utils.files:_serialize_roundtrip_yaml`
fn serialize_roundtrip_yaml(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let yaml_rt = locals.take("yaml_rt");
        let config = locals.take("config");
        let extra_content = locals.take("extra_content");
        let out = call(world, "utils.files:StringIO", Args::default()).await?;
        world
            .call(&yaml_rt, "dump", Args::new([config.clone(), out.clone()]))
            .await?;
        let text_ = op(
            world,
            Op::Add,
            &world.call(&out, "getvalue", Args::default()).await?,
            &{
                let first_1 = extra_content.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            },
        )
        .await?;
        let mut faithful = Val::None;
        let mut problem = Val::None;
        let mut done_2 = block(async {
            faithful = call(
                world,
                "utils.files:_reads_back_as",
                Args::new([text_.clone(), config.clone()]),
            )
            .await?;
            problem = text("the rewritten YAML reads back as different values");
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &world
                    .get(&world.look_up("utils.files:yaml").await?, "YAMLError")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_3.clone());
                done_2 = block(async {
                    let [part_5, part_6] = unpack(
                        world,
                        &Val::tuple([Val::Bool(false), {
                            let mut shown_4 = String::new();
                            shown_4.push_str("the rewritten YAML does not parse (");
                            shown_4 += &shown(
                                world,
                                &world
                                    .get(
                                        &call(world, "builtins:type", Args::new([exc.clone()]))
                                            .await?,
                                        "__name__",
                                    )
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_4.push_str(")");
                            Val::from(shown_4)
                        }]),
                    )
                    .await?;
                    faithful = part_5;
                    problem = part_6;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&faithful).await? {
            let refuse_overwrite = world
                .look_up("hermes_cli.config_read_errors:_refuse_overwrite")
                .await?;
            return Err(raised(
                world,
                &world
                    .call(
                        &refuse_overwrite,
                        "__call__",
                        Args::new([
                            path.clone(),
                            text("would have been rewritten incorrectly"),
                            call(world, "builtins:ValueError", Args::new([problem.clone()]))
                                .await?,
                            text("Make this change by editing the file directly."),
                        ]),
                    )
                    .await?,
            )
            .await);
        }
        Ok(text_.clone())
    })
}

/// `utils.files:_roundtrip_dump`
fn roundtrip_dump(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let yaml_rt = locals.take("yaml_rt");
        let config = locals.take("config");
        let extra_content = locals.take("extra_content");
        let text_ = Shared::of(
            call(
                world,
                "utils.files:_serialize_roundtrip_yaml",
                Args::new([path.clone(), yaml_rt.clone(), config.clone()])
                    .with("extra_content", extra_content.clone()),
            )
            .await?,
        );
        call(
            world,
            "utils.files:_atomic_write",
            Args::new([
                path.clone(),
                world.closure(
                    "utils.files:_roundtrip_dump.<locals>.<lambda>",
                    &[],
                    roundtrip_dump_lambda,
                    vec![Param {
                        name: "f",
                        kind: "",
                        default: None,
                    }],
                    &[("text", &text_)],
                ),
            ])
            .with("prefix", {
                let mut shown_1 = String::new();
                shown_1.push_str(".");
                shown_1 += &shown(world, &world.get(&path, "stem").await?, ' ', "").await?;
                shown_1.push_str("_");
                Val::from(shown_1)
            })
            .with(
                "mode",
                call(
                    world,
                    "utils.files:preserve_file_mode",
                    Args::new([path.clone()]),
                )
                .await?,
            ),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `utils.files:_roundtrip_dump.<locals>.<lambda>`
fn roundtrip_dump_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let f = locals.take("f");
        let text_ = locals.shared("text");
        Ok(world.call(&f, "write", Args::new([text_.get()])).await?)
    })
}

/// `utils.files:_apply_roundtrip_key_op`
fn apply_roundtrip_key_op(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let key_path = locals.take("key_path");
        let delete = locals.take("delete");
        let value = locals.take("value");
        let commentedmap = world.look_up("ruamel.yaml.comments:CommentedMap").await?;
        let greedy_literal_match = world
            .look_up("hermes_cli.config:_greedy_literal_match")
            .await?;
        let split_key_path = world.look_up("hermes_cli.config:_split_key_path").await?;
        let mut current = config.clone();
        let value_1 = Val::None;
        let mut parent = value_1.clone();
        let mut parent_key = value_1.clone();
        let mut moved = text("");
        let keys = world
            .call(&split_key_path, "__call__", Args::new([key_path.clone()]))
            .await?;
        let mut i = Val::Int(0);
        let mut rest = Val::None;
        loop {
            let remaining = item(
                world,
                &keys,
                &slice(world, i.clone(), Val::None, Val::None).await?,
            )
            .await?;
            let [part_3, part_4] = unpack(world, &{
                let first_2 = world
                    .call(
                        &greedy_literal_match,
                        "__call__",
                        Args::new([
                            call(world, "builtins:dict", Args::new([current.clone()])).await?,
                            remaining.clone(),
                        ]),
                    )
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    Val::tuple([item(world, &remaining, &Val::Int(0)).await?, Val::Int(1)])
                }
            })
            .await?;
            let seg = part_3;
            let consumed = part_4;
            if equal(
                world,
                &op(world, Op::Add, &i, &consumed).await?,
                &call(world, "builtins:len", Args::new([keys.clone()])).await?,
            )
            .await?
            {
                if world.is_true(&delete).await? {
                    if !contains(world, &current, &seg).await? {
                        return Ok(Val::Bool(false));
                    }
                    rest = call(
                        world,
                        "utils.files:_rt_remove",
                        Args::new([current.clone(), seg.clone()]),
                    )
                    .await?;
                    if !world.is_true(&current).await? && !parent.is_none() {
                        call(
                            world,
                            "utils.files:_rt_assign",
                            Args::new([
                                parent.clone(),
                                parent_key.clone(),
                                world
                                    .call(&commentedmap, "__call__", Args::default())
                                    .await?,
                            ]),
                        )
                        .await?;
                        call(
                            world,
                            "utils.files:_give_following",
                            Args::new([parent.clone(), parent_key.clone(), rest.clone()]),
                        )
                        .await?;
                    }
                } else {
                    if (contains(world, &current, &seg).await?)
                        && world
                            .is_true(
                                &call(
                                    world,
                                    "utils.files:_same_yaml_data",
                                    Args::new([item(world, &current, &seg).await?, value.clone()]),
                                )
                                .await?,
                            )
                            .await?
                    {
                        return Ok(Val::Bool(false));
                    }
                    call(
                        world,
                        "utils.files:_rt_assign",
                        Args::new([current.clone(), seg.clone(), value.clone()]),
                    )
                    .await?;
                    call(
                        world,
                        "utils.files:_give_following",
                        Args::new([current.clone(), seg.clone(), moved.clone()]),
                    )
                    .await?;
                }
                return Ok(Val::Bool(true));
            }
            let mut next_value = world
                .call(&current, "get", Args::new([seg.clone()]))
                .await?;
            if !(world.is_instance(&next_value, &commentedmap).await?)
                || !world.is_true(&next_value).await?
            {
                if world.is_true(&delete).await? {
                    return Ok(Val::Bool(false));
                }
                if contains(world, &current, &seg).await? {
                    moved = change(
                        world,
                        Op::Add,
                        &moved,
                        &call(
                            world,
                            "utils.files:_take_following",
                            Args::new([current.clone(), seg.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                } else if world.is_true(&current).await? {
                    moved = change(
                        world,
                        Op::Add,
                        &moved,
                        &call(
                            world,
                            "utils.files:_take_following",
                            Args::new([
                                current.clone(),
                                call(
                                    world,
                                    "builtins:next",
                                    Args::new([call(
                                        world,
                                        "builtins:reversed",
                                        Args::new([current.clone()]),
                                    )
                                    .await?]),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?;
                }
                next_value = world
                    .call(&commentedmap, "__call__", Args::default())
                    .await?;
                put_item(world, &current, &seg, next_value.clone()).await?;
            }
            let [part_5, part_6] =
                unpack(world, &Val::tuple([current.clone(), seg.clone()])).await?;
            parent = part_5;
            parent_key = part_6;
            current = next_value.clone();
            i = change(world, Op::Add, &i, &consumed).await?;
        }
    })
}

/// `utils.files:atomic_roundtrip_yaml_patch`
fn atomic_roundtrip_yaml_patch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut path = locals.take("path");
        let set_keys = locals.take("set_keys");
        let unset_keys = locals.take("unset_keys");
        let sets = if world.is_true(&set_keys).await? {
            call(world, "builtins:dict", Args::new([set_keys.clone()])).await?
        } else {
            NewDict::default().done()
        };
        let unsets = call(world, "builtins:tuple", Args::new([unset_keys.clone()])).await?;
        if !world.is_true(&sets).await? && !world.is_true(&unsets).await? {
            return Ok(Val::None);
        }
        path = call(world, "utils.files:Path", Args::new([path.clone()])).await?;
        if !world.is_true(&sets).await?
            && !(world
                .is_true(&world.call(&path, "exists", Args::default()).await?)
                .await?)
        {
            return Ok(Val::None);
        }
        let mkdir_under_hermes_home = world
            .look_up("hermes_constants:mkdir_under_hermes_home")
            .await?;
        world
            .call(
                &mkdir_under_hermes_home,
                "__call__",
                Args::new([world.get(&path, "parent").await?]),
            )
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "utils.files:_roundtrip_load",
                Args::new([path.clone()]),
            )
            .await?,
        )
        .await?;
        let yaml_rt = part_1;
        let config = part_2;
        let mut changed = Val::Bool(false);
        let mut key_path = Val::None;
        let mut each_3 =
            Each::of(world, &world.call(&sets, "items", Args::default()).await?).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            key_path = part_5;
            let value = part_6;
            changed = {
                let first_7 = call(
                    world,
                    "utils.files:_apply_roundtrip_key_op",
                    Args::new([config.clone(), key_path.clone()])
                        .with("delete", Val::Bool(false))
                        .with("value", value.clone()),
                )
                .await?;
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    changed.clone()
                }
            };
        }
        let mut each_8 = Each::of(world, &unsets).await?;
        while let Some(thing_9) = each_8.next(world).await? {
            key_path = thing_9;
            changed = {
                let first_10 = call(
                    world,
                    "utils.files:_apply_roundtrip_key_op",
                    Args::new([config.clone(), key_path.clone()]).with("delete", Val::Bool(true)),
                )
                .await?;
                if world.is_true(&first_10).await? {
                    first_10
                } else {
                    changed.clone()
                }
            };
        }
        if !world.is_true(&changed).await?
            && world
                .is_true(&world.call(&path, "exists", Args::default()).await?)
                .await?
        {
            return Ok(Val::None);
        }
        call(
            world,
            "utils.files:_roundtrip_dump",
            Args::new([path.clone(), yaml_rt.clone(), config.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `utils.files:atomic_roundtrip_yaml_update`
fn atomic_roundtrip_yaml_update(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let key_path = locals.take("key_path");
        let value = locals.take("value");
        if value.is_none() {
            call(
                world,
                "utils.files:atomic_roundtrip_yaml_patch",
                Args::new([path.clone()]).with("unset_keys", Val::tuple([key_path.clone()])),
            )
            .await?;
        } else {
            call(
                world,
                "utils.files:atomic_roundtrip_yaml_patch",
                Args::new([path.clone()]).with("set_keys", {
                    let new_1 = NewDict::default();
                    new_1.put(key_path.clone(), value.clone());
                    new_1.done()
                }),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `utils.files:_rt_value`
fn rt_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let commentedmap = world.look_up("ruamel.yaml.comments:CommentedMap").await?;
        let commentedseq = world.look_up("ruamel.yaml.comments:CommentedSeq").await?;
        let doublequotedscalarstring = world
            .look_up("ruamel.yaml.scalarstring:DoubleQuotedScalarString")
            .await?;
        if world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?
        {
            let node = world
                .call(&commentedmap, "__call__", Args::default())
                .await?;
            let mut each_1 =
                Each::of(world, &world.call(&value, "items", Args::default()).await?).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let [part_3, part_4] = unpack(world, &thing_2).await?;
                let k = part_3;
                let v = part_4;
                put_item(
                    world,
                    &node,
                    &k,
                    call(world, "utils.files:_rt_value", Args::new([v.clone()])).await?,
                )
                .await?;
            }
            return Ok(node.clone());
        }
        if world
            .is_instance(
                &value,
                &Val::tuple([world.name("builtins:list")?, world.name("builtins:tuple")?]),
            )
            .await?
        {
            return world
                .call(
                    &commentedseq,
                    "__call__",
                    Args::new([list({
                        let mut all_5 = Vec::new();
                        let mut each_6 = Each::of(world, &value).await?;
                        while let Some(thing_7) = each_6.next(world).await? {
                            let v_2 = thing_7;
                            all_5.push(
                                call(world, "utils.files:_rt_value", Args::new([v_2.clone()]))
                                    .await?,
                            );
                        }
                        all_5
                    })]),
                )
                .await;
        }
        if world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?
            && (contains(
                world,
                &world.look_up("utils.files:_YAML11_AMBIGUOUS_WORDS").await?,
                &world.call(&value, "lower", Args::default()).await?,
            )
            .await?)
        {
            return world
                .call(
                    &doublequotedscalarstring,
                    "__call__",
                    Args::new([value.clone()]),
                )
                .await;
        }
        Ok(value.clone())
    })
}

/// `utils.files:atomic_roundtrip_yaml_save`
fn atomic_roundtrip_yaml_save(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut path = locals.take("path");
        let new_state = locals.take("new_state");
        let extra_content_on_create = locals.take("extra_content_on_create");
        let commentedmap = Shared::of(world.look_up("ruamel.yaml.comments:CommentedMap").await?);
        let commentedseq = Shared::of(world.look_up("ruamel.yaml.comments:CommentedSeq").await?);
        let require_readable_config_before_write = world
            .look_up("hermes_cli.config:require_readable_config_before_write")
            .await?;
        let refuse_empty_read_overwrite = world
            .look_up("hermes_cli.config_read_errors:_refuse_empty_read_overwrite")
            .await?;
        path = call(world, "utils.files:Path", Args::new([path.clone()])).await?;
        let mkdir_under_hermes_home = world
            .look_up("hermes_constants:mkdir_under_hermes_home")
            .await?;
        world
            .call(
                &mkdir_under_hermes_home,
                "__call__",
                Args::new([world.get(&path, "parent").await?]),
            )
            .await?;
        world
            .call(
                &require_readable_config_before_write,
                "__call__",
                Args::new([path.clone()]),
            )
            .await?;
        let creating = Val::Bool(
            !(world
                .is_true(&world.call(&path, "exists", Args::default()).await?)
                .await?)
                || !(world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .call(
                                        &path,
                                        "read_text",
                                        Args::default().with("encoding", text("utf-8")),
                                    )
                                    .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?),
        );
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "utils.files:_roundtrip_load",
                Args::new([path.clone()]),
            )
            .await?,
        )
        .await?;
        let yaml_rt = part_1;
        let existing = part_2;
        world
            .call(
                &refuse_empty_read_overwrite,
                "__call__",
                Args::new([
                    path.clone(),
                    new_state.clone(),
                    existing.clone(),
                    new_state.clone(),
                ]),
            )
            .await?;
        let unchanged = Shared::of(world.closure(
            "utils.files:atomic_roundtrip_yaml_save.<locals>._unchanged",
            &[],
            atomic_roundtrip_yaml_save_unchanged,
            vec![
                Param {
                    name: "current",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "value",
                    kind: "",
                    default: None,
                },
            ],
            &[],
        ));
        let merge_item = Shared::of(Val::None);
        let merge_seq = Shared::of(world.closure(
            "utils.files:atomic_roundtrip_yaml_save.<locals>._merge_seq",
            &[],
            atomic_roundtrip_yaml_save_merge_seq,
            vec![
                Param {
                    name: "dst",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "src",
                    kind: "",
                    default: None,
                },
            ],
            &[("_merge_item", &merge_item)],
        ));
        let anchors = Shared::of(NewDict::default().done());
        let merge = Shared::of(Val::None);
        merge_item.set(world.closure(
            "utils.files:atomic_roundtrip_yaml_save.<locals>._merge_item",
            &[],
            atomic_roundtrip_yaml_save_merge_item,
            vec![
                Param {
                    name: "dst",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "key",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "value",
                    kind: "",
                    default: None,
                },
            ],
            &[
                ("CommentedMap", &commentedmap),
                ("CommentedSeq", &commentedseq),
                ("_merge", &merge),
                ("_merge_seq", &merge_seq),
                ("_unchanged", &unchanged),
                ("anchors", &anchors),
            ],
        ));
        merge.set(world.closure(
            "utils.files:atomic_roundtrip_yaml_save.<locals>._merge",
            &[],
            atomic_roundtrip_yaml_save_merge,
            vec![
                Param {
                    name: "dst",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "src",
                    kind: "",
                    default: None,
                },
            ],
            &[("_merge_item", &merge_item)],
        ));
        world
            .call(
                &merge.get(),
                "__call__",
                Args::new([existing.clone(), new_state.clone()]),
            )
            .await?;
        call(
            world,
            "utils.files:_roundtrip_dump",
            Args::new([path.clone(), yaml_rt.clone(), existing.clone()]).with(
                "extra_content",
                if world.is_true(&creating).await? {
                    extra_content_on_create.clone()
                } else {
                    Val::None
                },
            ),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `utils.files:atomic_roundtrip_yaml_save.<locals>._unchanged`
fn atomic_roundtrip_yaml_save_unchanged(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current = locals.take("current");
        let value = locals.take("value");
        Ok(Val::Bool(
            (equal(world, &current, &value).await?)
                && (is_same(
                    &Val::Bool(
                        world
                            .is_instance(&current, &world.name("builtins:bool")?)
                            .await?,
                    ),
                    &Val::Bool(
                        world
                            .is_instance(&value, &world.name("builtins:bool")?)
                            .await?,
                    ),
                )),
        ))
    })
}

/// `utils.files:atomic_roundtrip_yaml_save.<locals>._merge_seq`
fn atomic_roundtrip_yaml_save_merge_seq(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dst = locals.take("dst");
        let src = locals.take("src");
        let merge_item = locals.shared("_merge_item");
        let rest = if !equal(
            world,
            &call(world, "builtins:len", Args::new([src.clone()])).await?,
            &call(world, "builtins:len", Args::new([dst.clone()])).await?,
        )
        .await?
        {
            call(
                world,
                "utils.files:_take_following",
                Args::new([
                    dst.clone(),
                    op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:len", Args::new([dst.clone()])).await?,
                        &Val::Int(1),
                    )
                    .await?,
                ]),
            )
            .await?
        } else {
            text("")
        };
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([src.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let i = part_3;
            let value = part_4;
            if ordered(
                world,
                &i,
                &call(world, "builtins:len", Args::new([dst.clone()])).await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                world
                    .call(
                        &merge_item.get(),
                        "__call__",
                        Args::new([dst.clone(), i.clone(), value.clone()]),
                    )
                    .await?;
            } else {
                world
                    .call(
                        &dst,
                        "append",
                        Args::new([call(
                            world,
                            "utils.files:_rt_value",
                            Args::new([value.clone()]),
                        )
                        .await?]),
                    )
                    .await?;
            }
        }
        remove_item(
            world,
            &dst,
            &slice(
                world,
                call(world, "builtins:len", Args::new([src.clone()])).await?,
                Val::None,
                Val::None,
            )
            .await?,
        )
        .await?;
        call(
            world,
            "utils.files:_give_following",
            Args::new([
                dst.clone(),
                op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:len", Args::new([src.clone()])).await?,
                    &Val::Int(1),
                )
                .await?,
                rest.clone(),
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `utils.files:atomic_roundtrip_yaml_save.<locals>._merge_item`
fn atomic_roundtrip_yaml_save_merge_item(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dst = locals.take("dst");
        let key = locals.take("key");
        let value = locals.take("value");
        let commentedmap = locals.shared("CommentedMap");
        let commentedseq = locals.shared("CommentedSeq");
        let merge = locals.shared("_merge");
        let merge_seq = locals.shared("_merge_seq");
        let unchanged = locals.shared("_unchanged");
        let anchors = locals.shared("anchors");
        let mut current = item(world, &dst, &key).await?;
        if world
            .is_instance(
                &current,
                &Val::tuple([commentedmap.get(), commentedseq.get()]),
            )
            .await?
            && world
                .is_true(&world.call(&current, "yaml_anchor", Args::default()).await?)
                .await?
        {
            if !contains(
                world,
                &anchors.get(),
                &call(world, "builtins:id", Args::new([current.clone()])).await?,
            )
            .await?
            {
                let new_1 = Val::tuple([
                    value.clone(),
                    call(world, "utils.files:deepcopy", Args::new([current.clone()])).await?,
                ]);
                put_item(
                    world,
                    &anchors.get(),
                    &call(world, "builtins:id", Args::new([current.clone()])).await?,
                    new_1,
                )
                .await?;
            } else {
                let [part_2, part_3] = unpack(
                    world,
                    &item(
                        world,
                        &anchors.get(),
                        &call(world, "builtins:id", Args::new([current.clone()])).await?,
                    )
                    .await?,
                )
                .await?;
                let first = part_2;
                let original = part_3;
                if (!is_same(&first, &value))
                    && !(world
                        .is_true(
                            &call(
                                world,
                                "utils.files:_same_yaml_data",
                                Args::new([first.clone(), value.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                {
                    let value_4 =
                        call(world, "utils.files:deepcopy", Args::new([original.clone()])).await?;
                    current = value_4.clone();
                    put_item(world, &dst, &key, value_4.clone()).await?;
                    world
                        .call(&current, "yaml_set_anchor", Args::new([Val::None]))
                        .await?;
                }
            }
        }
        if world.is_true(&value).await?
            && world.is_true(&current).await?
            && world
                .is_instance(&value, &world.name("builtins:dict")?)
                .await?
            && world.is_instance(&current, &commentedmap.get()).await?
        {
            world
                .call(
                    &merge.get(),
                    "__call__",
                    Args::new([current.clone(), value.clone()]),
                )
                .await?;
        } else if world.is_true(&value).await?
            && world.is_true(&current).await?
            && world
                .is_instance(&value, &world.name("builtins:list")?)
                .await?
            && world.is_instance(&current, &commentedseq.get()).await?
        {
            world
                .call(
                    &merge_seq.get(),
                    "__call__",
                    Args::new([current.clone(), value.clone()]),
                )
                .await?;
        } else if !(world
            .is_true(
                &world
                    .call(
                        &unchanged.get(),
                        "__call__",
                        Args::new([current.clone(), value.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            call(
                world,
                "utils.files:_rt_assign",
                Args::new([
                    dst.clone(),
                    key.clone(),
                    call(world, "utils.files:_rt_value", Args::new([value.clone()])).await?,
                ]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `utils.files:atomic_roundtrip_yaml_save.<locals>._merge`
fn atomic_roundtrip_yaml_save_merge(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dst = locals.take("dst");
        let src = locals.take("src");
        let merge_item = locals.shared("_merge_item");
        let mut key = Val::None;
        let mut each_1 =
            Each::of(world, &world.call(&src, "items", Args::default()).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            key = part_3;
            let value = part_4;
            if contains(world, &dst, &key).await? {
                world
                    .call(
                        &merge_item.get(),
                        "__call__",
                        Args::new([dst.clone(), key.clone(), value.clone()]),
                    )
                    .await?;
            } else {
                call(
                    world,
                    "utils.files:_rt_assign",
                    Args::new([
                        dst.clone(),
                        key.clone(),
                        call(world, "utils.files:_rt_value", Args::new([value.clone()])).await?,
                    ]),
                )
                .await?;
            }
        }
        let mut each_5 = Each::of(
            world,
            &list({
                let mut all_7 = Vec::new();
                let mut each_8 = Each::of(world, &dst).await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    let k = thing_9;
                    if !(!contains(world, &src, &k).await?) {
                        continue;
                    }
                    all_7.push(k.clone());
                }
                all_7
            }),
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            key = thing_6;
            call(
                world,
                "utils.files:_rt_remove",
                Args::new([dst.clone(), key.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `utils.files:atomic_roundtrip_yaml_create_exclusive`
fn atomic_roundtrip_yaml_create_exclusive(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut path = locals.take("path");
        let new_state = locals.take("new_state");
        let mkdir_under_hermes_home = world
            .look_up("hermes_constants:mkdir_under_hermes_home")
            .await?;
        let publish_file_exclusive = world
            .look_up("utils.atomic_rename:publish_file_exclusive")
            .await?;
        path = call(world, "utils.files:Path", Args::new([path.clone()])).await?;
        let is_link = call(world, "posixpath:islink", Args::new([path.clone()])).await?;
        let dest = call(
            world,
            "utils.files:Path",
            Args::new([call(
                world,
                "utils.files:_publish_path",
                Args::new([call(world, "builtins:str", Args::new([path.clone()])).await?]),
            )
            .await?]),
        )
        .await?;
        if !world.is_true(&is_link).await? {
            world
                .call(
                    &mkdir_under_hermes_home,
                    "__call__",
                    Args::new([world.get(&dest, "parent").await?]),
                )
                .await?;
        }
        let yaml_rt = world
            .call(
                &world.look_up("utils.files:yaml").await?,
                "roundtrip_yaml",
                Args::default(),
            )
            .await?;
        let doc = call(
            world,
            "utils.files:_rt_value",
            Args::new([new_state.clone()]),
        )
        .await?;
        let text_ = call(
            world,
            "utils.files:_serialize_roundtrip_yaml",
            Args::new([dest.clone(), yaml_rt.clone(), doc.clone()]),
        )
        .await?;
        let [part_2, part_3] = unpack(
            world,
            &call(
                world,
                "tempfile:mkstemp",
                Args::default()
                    .with(
                        "dir",
                        call(
                            world,
                            "builtins:str",
                            Args::new([world.get(&dest, "parent").await?]),
                        )
                        .await?,
                    )
                    .with("prefix", {
                        let mut shown_1 = String::new();
                        shown_1.push_str(".");
                        shown_1 += &shown(world, &world.get(&dest, "stem").await?, ' ', "").await?;
                        shown_1.push_str("_");
                        Val::from(shown_1)
                    })
                    .with("suffix", text(".tmp")),
            )
            .await?,
        )
        .await?;
        let fd = part_2;
        let tmp_path = part_3;
        let done_4 = block(async {
            let scope_5 = call(
                world,
                "os:fdopen",
                Args::new([fd.clone(), text("w")]).with("encoding", text("utf-8")),
            )
            .await?;
            let entered_7 = enter(world, &scope_5).await?;
            let done_6 = block(async {
                let f = entered_7;
                world.call(&f, "write", Args::new([text_.clone()])).await?;
                world.call(&f, "flush", Args::default()).await?;
                call(
                    world,
                    "os:fsync",
                    Args::new([world.call(&f, "fileno", Args::default()).await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_5, done_6).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            call(
                world,
                "utils.files:restore_file_mode",
                Args::new([
                    call(world, "utils.files:Path", Args::new([tmp_path.clone()])).await?,
                    call(world, "utils.files:default_new_file_mode", Args::default()).await?,
                ]),
            )
            .await?;
            return Ok(Flow::Return(
                world
                    .call(
                        &publish_file_exclusive,
                        "__call__",
                        Args::new([
                            tmp_path.clone(),
                            call(world, "builtins:str", Args::new([dest.clone()])).await?,
                        ]),
                    )
                    .await?,
            ));
        })
        .await;
        let end_8 = block(async {
            let scope_9 = call(
                world,
                "utils.files:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_9).await?;
            let done_10 = block(async {
                call(world, "os:unlink", Args::new([tmp_path.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_9, done_10).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_8 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `utils.files:safe_json_loads`
fn safe_json_loads(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let default = locals.take("default");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(world, "json:loads", Args::new([text_.clone()])).await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.look_up("json:JSONDecodeError").await?,
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:RecursionError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(default.clone()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "utils.files:_is_contended_windows_replace_error",
        is_contended_windows_replace_error
    ),
    code!("utils.files:_replace_retry_delay", replace_retry_delay),
    code!("utils.files:_rewrite_in_place", rewrite_in_place),
    code!("utils.files:_copy_fallback", copy_fallback),
    code!("utils.files:atomic_yaml_write", atomic_yaml_write),
    code!("utils.files:_roundtrip_load", roundtrip_load),
    code!("utils.files:_entry_tail", entry_tail),
    code!("utils.files:_take_following", take_following),
    code!("utils.files:_give_following", give_following),
    code!("utils.files:_rt_remove", rt_remove),
    code!("utils.files:_rt_assign", rt_assign),
    code!("utils.files:_same_yaml_data", same_yaml_data),
    code!("utils.files:_reads_back_as", reads_back_as),
    code!(
        "utils.files:_serialize_roundtrip_yaml",
        serialize_roundtrip_yaml
    ),
    code!("utils.files:_roundtrip_dump", roundtrip_dump),
    code!(
        "utils.files:_apply_roundtrip_key_op",
        apply_roundtrip_key_op
    ),
    code!(
        "utils.files:atomic_roundtrip_yaml_patch",
        atomic_roundtrip_yaml_patch
    ),
    code!(
        "utils.files:atomic_roundtrip_yaml_update",
        atomic_roundtrip_yaml_update
    ),
    code!("utils.files:_rt_value", rt_value),
    code!(
        "utils.files:atomic_roundtrip_yaml_save",
        atomic_roundtrip_yaml_save
    ),
    code!(
        "utils.files:atomic_roundtrip_yaml_create_exclusive",
        atomic_roundtrip_yaml_create_exclusive
    ),
    code!("utils.files:safe_json_loads", safe_json_loads),
];
