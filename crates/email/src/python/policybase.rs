//! `email._policybase` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `email._policybase:validate_header_name`
fn validate_header_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        if !(world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("email._policybase:valid_header_name_re")
                            .await?,
                        "match",
                        Args::new([name.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("Header field name contains invalid characters: ");
                        shown_1 += &shown(world, &name, 'r', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `email._policybase:_PolicyBase.__init__`
fn policy_base_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let kw = locals.take("kw");
        let mut each_1 = Each::of(world, &world.call(&kw, "items", Args::default()).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let name = part_3;
            let value = part_4;
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([this.clone(), name.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &call(
                            world,
                            "builtins:super",
                            Args::new([
                                world.look_up("email._policybase:_PolicyBase").await?,
                                this.clone(),
                            ]),
                        )
                        .await?,
                        "__setattr__",
                        Args::new([name.clone(), value.clone()]),
                    )
                    .await?;
            } else {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:TypeError",
                        Args::new([world
                            .call(
                                &text("{!r} is an invalid keyword argument for {}"),
                                "format",
                                Args::new([
                                    name.clone(),
                                    world.get(&this, "__class__.__name__").await?,
                                ]),
                            )
                            .await?]),
                    )
                    .await?,
                )
                .await);
            }
        }
        Ok(Val::None)
    })
}

/// `email._policybase:_PolicyBase.__repr__`
fn policy_base_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let args_ = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&this, "__dict__").await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let name = part_4;
                let value = part_5;
                all_1.push(
                    world
                        .call(
                            &text("{}={!r}"),
                            "format",
                            Args::new([name.clone(), value.clone()]),
                        )
                        .await?,
                );
            }
            all_1
        });
        world
            .call(
                &text("{}({})"),
                "format",
                Args::new([
                    world.get(&this, "__class__.__name__").await?,
                    world
                        .call(&text(", "), "join", Args::new([args_.clone()]))
                        .await?,
                ]),
            )
            .await
    })
}

/// `email._policybase:_PolicyBase.clone`
fn policy_base_clone(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let kw = locals.take("kw");
        let newpolicy = world
            .call(
                &world.get(&this, "__class__").await?,
                "__new__",
                Args::new([world.get(&this, "__class__").await?]),
            )
            .await?;
        let mut attr = Val::None;
        let mut value = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world.get(&this, "__dict__").await?,
                    "items",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            attr = part_3;
            value = part_4;
            call(
                world,
                "builtins:object.__setattr__",
                Args::new([newpolicy.clone(), attr.clone(), value.clone()]),
            )
            .await?;
        }
        let mut each_5 = Each::of(world, &world.call(&kw, "items", Args::default()).await?).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let [part_7, part_8] = unpack(world, &thing_6).await?;
            attr = part_7;
            value = part_8;
            if !(world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([this.clone(), attr.clone()]),
                    )
                    .await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:TypeError",
                        Args::new([world
                            .call(
                                &text("{!r} is an invalid keyword argument for {}"),
                                "format",
                                Args::new([
                                    attr.clone(),
                                    world.get(&this, "__class__.__name__").await?,
                                ]),
                            )
                            .await?]),
                    )
                    .await?,
                )
                .await);
            }
            call(
                world,
                "builtins:object.__setattr__",
                Args::new([newpolicy.clone(), attr.clone(), value.clone()]),
            )
            .await?;
        }
        Ok(newpolicy.clone())
    })
}

/// `email._policybase:_PolicyBase.__setattr__`
fn policy_base_setattr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let mut msg = Val::None;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([this.clone(), name.clone()]),
                )
                .await?,
            )
            .await?
        {
            msg = text("{!r} object attribute {!r} is read-only");
        } else {
            msg = text("{!r} object has no attribute {!r}");
        }
        return Err(raised(
            world,
            &call(
                world,
                "builtins:AttributeError",
                Args::new([world
                    .call(
                        &msg,
                        "format",
                        Args::new([world.get(&this, "__class__.__name__").await?, name.clone()]),
                    )
                    .await?]),
            )
            .await?,
        )
        .await);
    })
}

/// `email._policybase:_PolicyBase.__add__`
fn policy_base_add(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let other = locals.take("other");
        world
            .call(
                &this,
                "clone",
                Args::default()
                    .all_named(&world.get(&other, "__dict__").await?, world)
                    .await?,
            )
            .await
    })
}

/// `email._policybase:Policy.handle_defect`
fn policy_handle_defect(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let obj = locals.take("obj");
        let defect = locals.take("defect");
        if world
            .is_true(&world.get(&this, "raise_on_defect").await?)
            .await?
        {
            return Err(raised(world, &defect).await);
        }
        world
            .call(
                &this,
                "register_defect",
                Args::new([obj.clone(), defect.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `email._policybase:Policy.register_defect`
fn policy_register_defect(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let obj = locals.take("obj");
        let defect = locals.take("defect");
        world
            .call(
                &world.get(&obj, "defects").await?,
                "append",
                Args::new([defect.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `email._policybase:Policy.header_max_count`
fn policy_header_max_count(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `email._policybase:Policy.header_source_parse`
fn policy_header_source_parse(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        return Err(raised(world, &world.name("builtins:NotImplementedError")?).await);
    })
}

/// `email._policybase:Policy.header_store_parse`
fn policy_header_store_parse(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        return Err(raised(world, &world.name("builtins:NotImplementedError")?).await);
    })
}

/// `email._policybase:Policy.header_fetch_parse`
fn policy_header_fetch_parse(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        return Err(raised(world, &world.name("builtins:NotImplementedError")?).await);
    })
}

/// `email._policybase:Policy.fold`
fn policy_fold(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        return Err(raised(world, &world.name("builtins:NotImplementedError")?).await);
    })
}

/// `email._policybase:Policy.fold_binary`
fn policy_fold_binary(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        return Err(raised(world, &world.name("builtins:NotImplementedError")?).await);
    })
}

/// `email._policybase:Compat32._sanitize_header`
fn compat32_sanitize_header(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let value = locals.take("value");
        if !(world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?)
        {
            return Ok(value.clone());
        }
        if world
            .is_true(
                &call(
                    world,
                    "email._policybase:_has_surrogates",
                    Args::new([value.clone()]),
                )
                .await?,
            )
            .await?
        {
            return call(
                world,
                "email.header:Header",
                Args::new([value.clone()])
                    .with("charset", world.look_up("email.charset:UNKNOWN8BIT").await?)
                    .with("header_name", name.clone()),
            )
            .await;
        } else {
            return Ok(value.clone());
        }
    })
}

/// `email._policybase:Compat32.header_source_parse`
fn compat32_header_source_parse(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sourcelines = locals.take("sourcelines");
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(
                    &item(world, &sourcelines, &Val::Int(0)).await?,
                    "split",
                    Args::new([text(":"), Val::Int(1)]),
                )
                .await?,
        )
        .await?;
        let name = part_1;
        let mut value = part_2;
        value = world
            .call(
                &world
                    .call(
                        &text(""),
                        "join",
                        Args::new([Val::tuple({
                            let mut all_3 = Vec::new();
                            all_3.push(value.clone());
                            all_3.extend(
                                world
                                    .items(
                                        &item(
                                            world,
                                            &sourcelines,
                                            &slice(world, Val::Int(1), Val::None, Val::None)
                                                .await?,
                                        )
                                        .await?,
                                    )
                                    .await?,
                            );
                            all_3
                        })]),
                    )
                    .await?,
                "lstrip",
                Args::new([text(" \t\r\n")]),
            )
            .await?;
        Ok(Val::tuple([
            name.clone(),
            world
                .call(&value, "rstrip", Args::new([text("\r\n")]))
                .await?,
        ]))
    })
}

/// `email._policybase:Compat32.header_store_parse`
fn compat32_header_store_parse(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let value = locals.take("value");
        call(
            world,
            "email._policybase:validate_header_name",
            Args::new([name.clone()]),
        )
        .await?;
        Ok(Val::tuple([name.clone(), value.clone()]))
    })
}

/// `email._policybase:Compat32.header_fetch_parse`
fn compat32_header_fetch_parse(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let value = locals.take("value");
        world
            .call(
                &this,
                "_sanitize_header",
                Args::new([name.clone(), value.clone()]),
            )
            .await
    })
}

/// `email._policybase:Compat32.fold`
fn compat32_fold(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let value = locals.take("value");
        world
            .call(
                &this,
                "_fold",
                Args::new([name.clone(), value.clone()]).with("sanitize", Val::Bool(true)),
            )
            .await
    })
}

/// `email._policybase:Compat32.fold_binary`
fn compat32_fold_binary(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let value = locals.take("value");
        let folded = world
            .call(
                &this,
                "_fold",
                Args::new([name.clone(), value.clone()]).with(
                    "sanitize",
                    Val::Bool(
                        equal(world, &world.get(&this, "cte_type").await?, &text("7bit")).await?,
                    ),
                ),
            )
            .await?;
        world
            .call(
                &folded,
                "encode",
                Args::new([text("ascii"), text("surrogateescape")]),
            )
            .await
    })
}

/// `email._policybase:Compat32._fold`
fn compat32_fold_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let value = locals.take("value");
        let sanitize = locals.take("sanitize");
        let parts = list(vec![]);
        world
            .call(
                &parts,
                "append",
                Args::new([op(world, Op::Mod, &text("%s: "), &name).await?]),
            )
            .await?;
        let mut h = Val::None;
        if world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?
        {
            if world
                .is_true(
                    &call(
                        world,
                        "email._policybase:_has_surrogates",
                        Args::new([value.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                if world.is_true(&sanitize).await? {
                    h = call(
                        world,
                        "email.header:Header",
                        Args::new([value.clone()])
                            .with("charset", world.look_up("email.charset:UNKNOWN8BIT").await?)
                            .with("header_name", name.clone()),
                    )
                    .await?;
                } else {
                    world
                        .call(&parts, "append", Args::new([value.clone()]))
                        .await?;
                    h = Val::None;
                }
            } else {
                h = call(
                    world,
                    "email.header:Header",
                    Args::new([value.clone()]).with("header_name", name.clone()),
                )
                .await?;
            }
        } else {
            h = value.clone();
        }
        if !h.is_none() {
            let mut maxlinelen = Val::Int(0);
            if !world.get(&this, "max_line_length").await?.is_none() {
                maxlinelen = world.get(&this, "max_line_length").await?;
            }
            world
                .call(
                    &parts,
                    "append",
                    Args::new([world
                        .call(
                            &h,
                            "encode",
                            Args::default()
                                .with("linesep", world.get(&this, "linesep").await?)
                                .with("maxlinelen", maxlinelen.clone()),
                        )
                        .await?]),
                )
                .await?;
        }
        world
            .call(
                &parts,
                "append",
                Args::new([world.get(&this, "linesep").await?]),
            )
            .await?;
        world
            .call(&text(""), "join", Args::new([parts.clone()]))
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "email._policybase:validate_header_name",
        validate_header_name
    ),
    code!("email._policybase:_PolicyBase.__init__", policy_base_init),
    code!("email._policybase:_PolicyBase.__repr__", policy_base_repr),
    code!("email._policybase:_PolicyBase.clone", policy_base_clone),
    code!(
        "email._policybase:_PolicyBase.__setattr__",
        policy_base_setattr
    ),
    code!("email._policybase:_PolicyBase.__add__", policy_base_add),
    code!(
        "email._policybase:Policy.handle_defect",
        policy_handle_defect
    ),
    code!(
        "email._policybase:Policy.register_defect",
        policy_register_defect
    ),
    code!(
        "email._policybase:Policy.header_max_count",
        policy_header_max_count
    ),
    code!(
        "email._policybase:Policy.header_source_parse",
        policy_header_source_parse
    ),
    code!(
        "email._policybase:Policy.header_store_parse",
        policy_header_store_parse
    ),
    code!(
        "email._policybase:Policy.header_fetch_parse",
        policy_header_fetch_parse
    ),
    code!("email._policybase:Policy.fold", policy_fold),
    code!("email._policybase:Policy.fold_binary", policy_fold_binary),
    code!(
        "email._policybase:Compat32._sanitize_header",
        compat32_sanitize_header
    ),
    code!(
        "email._policybase:Compat32.header_source_parse",
        compat32_header_source_parse
    ),
    code!(
        "email._policybase:Compat32.header_store_parse",
        compat32_header_store_parse
    ),
    code!(
        "email._policybase:Compat32.header_fetch_parse",
        compat32_header_fetch_parse
    ),
    code!("email._policybase:Compat32.fold", compat32_fold),
    code!(
        "email._policybase:Compat32.fold_binary",
        compat32_fold_binary
    ),
    code!("email._policybase:Compat32._fold", compat32_fold_2),
];
