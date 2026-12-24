//! `ruamel.yaml.compat` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `ruamel.yaml.compat:ordereddict.insert`
fn ordereddict_insert(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let pos = locals.take("pos");
        let key = locals.take("key");
        let value = locals.take("value");
        if ordered(
            world,
            &pos,
            &call(world, "builtins:len", Args::new([this.clone()])).await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            put_item(world, &this, &key, value.clone()).await?;
            return Ok(Val::None);
        }
        let od = call(world, "ruamel.yaml.compat:ordereddict", Args::default()).await?;
        world.call(&od, "update", Args::new([this.clone()])).await?;
        let mut each_1 = Each::of(world, &od).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let k = thing_2;
            remove_item(world, &this, &k).await?;
        }
        let mut each_3 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([od.clone()])).await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let index = part_5;
            let old_key = part_6;
            if equal(world, &pos, &index).await? {
                put_item(world, &this, &key, value.clone()).await?;
            }
            put_item(world, &this, &old_key, item(world, &od, &old_key).await?).await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.compat:with_metaclass`
fn with_metaclass(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let meta = locals.take("meta");
        let bases = locals.take("bases");
        world
            .call(
                &meta,
                "__call__",
                Args::new([text("NewBase"), bases.clone(), NewDict::default().done()]),
            )
            .await
    })
}

/// `ruamel.yaml.compat:ObjectCounter.__init__`
fn object_counter_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.set(&this, "map", NewDict::default().done()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.compat:ObjectCounter.__call__`
fn object_counter_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let k = locals.take("k");
        let new_1 = op(
            world,
            Op::Add,
            &world
                .call(
                    &world.get(&this, "map").await?,
                    "get",
                    Args::new([k.clone(), Val::Int(0)]),
                )
                .await?,
            &Val::Int(1),
        )
        .await?;
        put_item(world, &world.get(&this, "map").await?, &k, new_1).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.compat:ObjectCounter.dump`
fn object_counter_dump(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:sorted",
                Args::new([world.get(&this, "map").await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let k = thing_2;
            call(
                world,
                "sys:stdout.write",
                Args::new([{
                    let mut shown_3 = String::new();
                    shown_3 += &shown(world, &k, ' ', "").await?;
                    shown_3.push_str(" -> ");
                    shown_3 += &shown(
                        world,
                        &item(world, &world.get(&this, "map").await?, &k).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_3)
                }]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.compat:dbg`
fn dbg(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let val = locals.take("val");
        let mut debug = world.look_up("ruamel.yaml.compat:_debug").await?;
        if debug.is_none() {
            let debugx = call(world, "os:environ.get", Args::new([text("YAMLDEBUG")])).await?;
            if debugx.is_none() {
                debug = Val::Int(0);
            } else {
                debug = call(world, "builtins:int", Args::new([debugx.clone()])).await?;
            }
        }
        if val.is_none() {
            return Ok(debug.clone());
        }
        op(world, Op::And, &debug, &val).await
    })
}

/// `ruamel.yaml.compat:Nprint.__init__`
fn nprint_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let file_name = locals.take("file_name");
        world.set(&this, "_max_print", Val::None).await?;
        world.set(&this, "_count", Val::None).await?;
        world.set(&this, "_file_name", file_name.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.compat:Nprint.__call__`
fn nprint_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let args_ = locals.take("args");
        let kw = locals.take("kw");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:bool",
                    Args::new([world.look_up("ruamel.yaml.compat:_debug").await?]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let traceback = world.look_up("traceback").await?;
        let out = if world.get(&this, "_file_name").await?.is_none() {
            world.look_up("sys:stdout").await?
        } else {
            call(
                world,
                "builtins:open",
                Args::new([world.get(&this, "_file_name").await?, text("a")]),
            )
            .await?
        };
        let dbgprint = world.name("builtins:print")?;
        let kw1 = world.call(&kw, "copy", Args::default()).await?;
        put_item(world, &kw1, &text("file"), out.clone()).await?;
        world
            .call(
                &dbgprint,
                "__call__",
                Args::default()
                    .all(&args_, world)
                    .await?
                    .all_named(&kw1, world)
                    .await?,
            )
            .await?;
        world.call(&out, "flush", Args::default()).await?;
        if !world.get(&this, "_max_print").await?.is_none() {
            if world.get(&this, "_count").await?.is_none() {
                world
                    .set(&this, "_count", world.get(&this, "_max_print").await?)
                    .await?;
            }
            let own_1 = this.clone();
            let new = change(
                world,
                Op::Sub,
                &world.get(&own_1, "_count").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_1, "_count", new).await?;
            if equal(world, &world.get(&this, "_count").await?, &Val::Int(0)).await? {
                world
                    .call(&dbgprint, "__call__", Args::new([text("forced exit\n")]))
                    .await?;
                world
                    .call(&traceback, "print_stack", Args::default())
                    .await?;
                world.call(&out, "flush", Args::default()).await?;
                call(world, "sys:exit", Args::new([Val::Int(0)])).await?;
            }
        }
        if world
            .is_true(&world.get(&this, "_file_name").await?)
            .await?
        {
            world.call(&out, "close", Args::default()).await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.compat:Nprint.set_max_print`
fn nprint_set_max_print(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let i = locals.take("i");
        world.set(&this, "_max_print", i.clone()).await?;
        world.set(&this, "_count", Val::None).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.compat:Nprint.fp`
fn nprint_fp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mode = locals.take("mode");
        let out = if world.get(&this, "_file_name").await?.is_none() {
            world.look_up("sys:stdout").await?
        } else {
            call(
                world,
                "builtins:open",
                Args::new([world.get(&this, "_file_name").await?, mode.clone()]),
            )
            .await?
        };
        Ok(out.clone())
    })
}

/// `ruamel.yaml.compat:check_namespace_char`
fn check_namespace_char(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ch = locals.take("ch");
        if 'compare: {
            let side_3 = text("!");
            let side_1 = ch.clone();
            if !(ordered(world, &side_3, &side_1, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_2 = text("~");
            if !(ordered(world, &side_1, &side_2, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            true
        } {
            return Ok(Val::Bool(true));
        }
        if 'compare: {
            let side_6 = text("\u{a0}");
            let side_4 = ch.clone();
            if !(ordered(world, &side_6, &side_4, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_5 = text("\u{d7ff}");
            if !(ordered(world, &side_4, &side_5, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            true
        } {
            return Ok(Val::Bool(true));
        }
        if ('compare: {
            let side_9 = text("\u{e000}");
            let side_7 = ch.clone();
            if !(ordered(world, &side_9, &side_7, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_8 = text("�");
            if !(ordered(world, &side_7, &side_8, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            true
        }) && (!equal(world, &ch, &text("\u{feff}")).await?)
        {
            return Ok(Val::Bool(true));
        }
        if 'compare: {
            let side_12 = text("𐀀");
            let side_10 = ch.clone();
            if !(ordered(world, &side_12, &side_10, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_11 = text("\u{10ffff}");
            if !(ordered(world, &side_10, &side_11, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            true
        } {
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool(false))
    })
}

/// `ruamel.yaml.compat:check_anchorname_char`
fn check_anchorname_char(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ch = locals.take("ch");
        if contains(world, &text(",[]{}"), &ch).await? {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "ruamel.yaml.compat:check_namespace_char",
            Args::new([ch.clone()]),
        )
        .await
    })
}

/// `ruamel.yaml.compat:version_tnf`
fn version_tnf(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let t1 = locals.take("t1");
        let t2 = locals.take("t2");
        let version_info = world.look_up("ruamel.yaml:version_info").await?;
        if ordered(world, &version_info, &t1, std::cmp::Ordering::is_lt).await? {
            return Ok(Val::Bool(true));
        }
        if !t2.is_none() && (ordered(world, &version_info, &t2, std::cmp::Ordering::is_lt).await?) {
            return Ok(Val::None);
        }
        Ok(Val::Bool(false))
    })
}

/// `ruamel.yaml.compat:MutableSliceableSequence.__getitem__`
fn mutable_sliceable_sequence_getitem(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let index = locals.take("index");
        if !(world
            .is_instance(&index, &world.name("builtins:slice")?)
            .await?)
        {
            return world
                .call(&this, "__getsingleitem__", Args::new([index.clone()]))
                .await;
        }
        world
            .call(
                &call(world, "builtins:type", Args::new([this.clone()])).await?,
                "__call__",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &call(
                            world,
                            "builtins:range",
                            Args::default()
                                .all(
                                    &world
                                        .call(
                                            &index,
                                            "indices",
                                            Args::new([call(
                                                world,
                                                "builtins:len",
                                                Args::new([this.clone()]),
                                            )
                                            .await?]),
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
                        let i = thing_3;
                        all_1.push(item(world, &this, &i).await?);
                    }
                    all_1
                })]),
            )
            .await
    })
}

/// `ruamel.yaml.compat:MutableSliceableSequence.__setitem__`
fn mutable_sliceable_sequence_setitem(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let index = locals.take("index");
        let value = locals.take("value");
        if !(world
            .is_instance(&index, &world.name("builtins:slice")?)
            .await?)
        {
            return world
                .call(
                    &this,
                    "__setsingleitem__",
                    Args::new([index.clone(), value.clone()]),
                )
                .await;
        }
        if !(world
            .is_true(&call(world, "builtins:iter", Args::new([value.clone()])).await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(world, "builtins:AssertionError", Args::default()).await?,
            )
            .await);
        }
        if world.get(&index, "step").await?.is_none() {
            remove_item(
                world,
                &this,
                &slice(
                    world,
                    world.get(&index, "start").await?,
                    world.get(&index, "stop").await?,
                    Val::None,
                )
                .await?,
            )
            .await?;
            let mut each_1 = Each::of(
                world,
                &call(world, "builtins:reversed", Args::new([value.clone()])).await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let elem = thing_2;
                world
                    .call(
                        &this,
                        "insert",
                        Args::new([
                            if world.get(&index, "start").await?.is_none() {
                                Val::Int(0)
                            } else {
                                world.get(&index, "start").await?
                            },
                            elem.clone(),
                        ]),
                    )
                    .await?;
            }
        } else {
            let range_parms = world
                .call(
                    &index,
                    "indices",
                    Args::new([call(world, "builtins:len", Args::new([this.clone()])).await?]),
                )
                .await?;
            let nr_assigned_items = op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Floor,
                    &op(
                        world,
                        Op::Sub,
                        &op(
                            world,
                            Op::Sub,
                            &item(world, &range_parms, &Val::Int(1)).await?,
                            &item(world, &range_parms, &Val::Int(0)).await?,
                        )
                        .await?,
                        &Val::Int(1),
                    )
                    .await?,
                    &item(world, &range_parms, &Val::Int(2)).await?,
                )
                .await?,
                &Val::Int(1),
            )
            .await?;
            if ordered(
                world,
                &nr_assigned_items,
                &call(world, "builtins:len", Args::new([value.clone()])).await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:TypeError",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3.push_str("too many elements in value ");
                            shown_3 += &shown(world, &nr_assigned_items, ' ', "").await?;
                            shown_3.push_str(" < ");
                            shown_3 += &shown(
                                world,
                                &call(world, "builtins:len", Args::new([value.clone()])).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_3)
                        }]),
                    )
                    .await?,
                )
                .await);
            } else if ordered(
                world,
                &nr_assigned_items,
                &call(world, "builtins:len", Args::new([value.clone()])).await?,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:TypeError",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("not enough elements in value ");
                            shown_4 += &shown(world, &nr_assigned_items, ' ', "").await?;
                            shown_4.push_str(" > ");
                            shown_4 += &shown(
                                world,
                                &call(world, "builtins:len", Args::new([value.clone()])).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_4)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            let mut each_5 = Each::of(
                world,
                &call(
                    world,
                    "builtins:enumerate",
                    Args::new([call(
                        world,
                        "builtins:range",
                        Args::default().all(&range_parms, world).await?,
                    )
                    .await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let [part_7, part_8] = unpack(world, &thing_6).await?;
                let idx = part_7;
                let i = part_8;
                put_item(world, &this, &i, item(world, &value, &idx).await?).await?;
            }
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.compat:MutableSliceableSequence.__delitem__`
fn mutable_sliceable_sequence_delitem(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let index = locals.take("index");
        if !(world
            .is_instance(&index, &world.name("builtins:slice")?)
            .await?)
        {
            return world
                .call(&this, "__delsingleitem__", Args::new([index.clone()]))
                .await;
        }
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:reversed",
                Args::new([call(
                    world,
                    "builtins:range",
                    Args::default()
                        .all(
                            &world
                                .call(
                                    &index,
                                    "indices",
                                    Args::new([call(
                                        world,
                                        "builtins:len",
                                        Args::new([this.clone()]),
                                    )
                                    .await?]),
                                )
                                .await?,
                            world,
                        )
                        .await?,
                )
                .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let i = thing_2;
            remove_item(world, &this, &i).await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.compat:MutableSliceableSequence.__getsingleitem__`
fn mutable_sliceable_sequence_getsingleitem(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        return Err(raised(world, &world.name("builtins:IndexError")?).await);
    })
}

/// `ruamel.yaml.compat:MutableSliceableSequence.__setsingleitem__`
fn mutable_sliceable_sequence_setsingleitem(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        return Err(raised(world, &world.name("builtins:IndexError")?).await);
    })
}

/// `ruamel.yaml.compat:MutableSliceableSequence.__delsingleitem__`
fn mutable_sliceable_sequence_delsingleitem(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        return Err(raised(world, &world.name("builtins:IndexError")?).await);
    })
}

pub(super) static NAMES: Names = &[
    code!("ruamel.yaml.compat:ordereddict.insert", ordereddict_insert),
    code!("ruamel.yaml.compat:with_metaclass", with_metaclass),
    code!(
        "ruamel.yaml.compat:ObjectCounter.__init__",
        object_counter_init
    ),
    code!(
        "ruamel.yaml.compat:ObjectCounter.__call__",
        object_counter_call
    ),
    code!("ruamel.yaml.compat:ObjectCounter.dump", object_counter_dump),
    code!("ruamel.yaml.compat:dbg", dbg),
    code!("ruamel.yaml.compat:Nprint.__init__", nprint_init),
    code!("ruamel.yaml.compat:Nprint.__call__", nprint_call),
    code!(
        "ruamel.yaml.compat:Nprint.set_max_print",
        nprint_set_max_print
    ),
    code!("ruamel.yaml.compat:Nprint.fp", nprint_fp),
    code!(
        "ruamel.yaml.compat:check_namespace_char",
        check_namespace_char
    ),
    code!(
        "ruamel.yaml.compat:check_anchorname_char",
        check_anchorname_char
    ),
    code!("ruamel.yaml.compat:version_tnf", version_tnf),
    code!(
        "ruamel.yaml.compat:MutableSliceableSequence.__getitem__",
        mutable_sliceable_sequence_getitem
    ),
    code!(
        "ruamel.yaml.compat:MutableSliceableSequence.__setitem__",
        mutable_sliceable_sequence_setitem
    ),
    code!(
        "ruamel.yaml.compat:MutableSliceableSequence.__delitem__",
        mutable_sliceable_sequence_delitem
    ),
    code!(
        "ruamel.yaml.compat:MutableSliceableSequence.__getsingleitem__",
        mutable_sliceable_sequence_getsingleitem
    ),
    code!(
        "ruamel.yaml.compat:MutableSliceableSequence.__setsingleitem__",
        mutable_sliceable_sequence_setsingleitem
    ),
    code!(
        "ruamel.yaml.compat:MutableSliceableSequence.__delsingleitem__",
        mutable_sliceable_sequence_delsingleitem
    ),
];
