//! `ruamel.yaml.scalarstring` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `ruamel.yaml.scalarstring:ScalarString.__new__`
fn scalar_string_new(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let args_ = locals.take("args");
        let kw = locals.take("kw");
        let anchor = world
            .call(&kw, "pop", Args::new([text("anchor"), Val::None]))
            .await?;
        let ret_val = world
            .call(
                &world.name("builtins:str")?,
                "__new__",
                Args::new([cls.clone()])
                    .all(&args_, world)
                    .await?
                    .all_named(&kw, world)
                    .await?,
            )
            .await?;
        if !anchor.is_none() {
            world
                .call(
                    &ret_val,
                    "yaml_set_anchor",
                    Args::new([anchor.clone()]).with("always_dump", Val::Bool(true)),
                )
                .await?;
        }
        Ok(ret_val.clone())
    })
}

/// `ruamel.yaml.scalarstring:ScalarString.replace`
fn scalar_string_replace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let old = locals.take("old");
        let new = locals.take("new");
        let maxreplace = locals.take("maxreplace");
        world
            .call(
                &call(world, "builtins:type", Args::new([this.clone()])).await?,
                "__call__",
                Args::new([world
                    .call(
                        &world.name("builtins:str")?,
                        "replace",
                        Args::new([this.clone(), old.clone(), new.clone(), maxreplace.clone()]),
                    )
                    .await?]),
            )
            .await
    })
}

/// `ruamel.yaml.scalarstring:ScalarString.anchor`
fn scalar_string_anchor(mut locals: Locals) -> BoxFuture<'static, Result> {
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
                                &world.look_up("ruamel.yaml.scalarstring:Anchor").await?,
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
                            &world.look_up("ruamel.yaml.scalarstring:Anchor").await?,
                            "attrib",
                        )
                        .await?,
                    call(world, "ruamel.yaml.scalarstring:Anchor", Args::default()).await?,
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
                        &world.look_up("ruamel.yaml.scalarstring:Anchor").await?,
                        "attrib",
                    )
                    .await?,
            ]),
        )
        .await
    })
}

/// `ruamel.yaml.scalarstring:ScalarString.yaml_anchor`
fn scalar_string_yaml_anchor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let any = locals.take("any");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([
                        this.clone(),
                        world
                            .get(
                                &world.look_up("ruamel.yaml.scalarstring:Anchor").await?,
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
        if world.is_true(&any).await?
            || world
                .is_true(&world.get(&this, "anchor.always_dump").await?)
                .await?
        {
            return world.get(&this, "anchor").await;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scalarstring:ScalarString.yaml_set_anchor`
fn scalar_string_yaml_set_anchor(mut locals: Locals) -> BoxFuture<'static, Result> {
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

/// `ruamel.yaml.scalarstring:LiteralScalarString.__new__`
fn literal_scalar_string_new(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let value = locals.take("value");
        let anchor = locals.take("anchor");
        world
            .call(
                &world
                    .look_up("ruamel.yaml.scalarstring:ScalarString")
                    .await?,
                "__new__",
                Args::new([cls.clone(), value.clone()]).with("anchor", anchor.clone()),
            )
            .await
    })
}

/// `ruamel.yaml.scalarstring:FoldedScalarString.__new__`
fn folded_scalar_string_new(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let value = locals.take("value");
        let anchor = locals.take("anchor");
        world
            .call(
                &world
                    .look_up("ruamel.yaml.scalarstring:ScalarString")
                    .await?,
                "__new__",
                Args::new([cls.clone(), value.clone()]).with("anchor", anchor.clone()),
            )
            .await
    })
}

/// `ruamel.yaml.scalarstring:SingleQuotedScalarString.__new__`
fn single_quoted_scalar_string_new(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let value = locals.take("value");
        let anchor = locals.take("anchor");
        world
            .call(
                &world
                    .look_up("ruamel.yaml.scalarstring:ScalarString")
                    .await?,
                "__new__",
                Args::new([cls.clone(), value.clone()]).with("anchor", anchor.clone()),
            )
            .await
    })
}

/// `ruamel.yaml.scalarstring:DoubleQuotedScalarString.__new__`
fn double_quoted_scalar_string_new(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let value = locals.take("value");
        let anchor = locals.take("anchor");
        world
            .call(
                &world
                    .look_up("ruamel.yaml.scalarstring:ScalarString")
                    .await?,
                "__new__",
                Args::new([cls.clone(), value.clone()]).with("anchor", anchor.clone()),
            )
            .await
    })
}

/// `ruamel.yaml.scalarstring:PlainScalarString.__new__`
fn plain_scalar_string_new(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let value = locals.take("value");
        let anchor = locals.take("anchor");
        world
            .call(
                &world
                    .look_up("ruamel.yaml.scalarstring:ScalarString")
                    .await?,
                "__new__",
                Args::new([cls.clone(), value.clone()]).with("anchor", anchor.clone()),
            )
            .await
    })
}

/// `ruamel.yaml.scalarstring:preserve_literal`
fn preserve_literal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        call(
            world,
            "ruamel.yaml.scalarstring:LiteralScalarString",
            Args::new([world
                .call(
                    &world
                        .call(&s, "replace", Args::new([text("\r\n"), text("\n")]))
                        .await?,
                    "replace",
                    Args::new([text("\r"), text("\n")]),
                )
                .await?]),
        )
        .await
    })
}

/// `ruamel.yaml.scalarstring:walk_tree`
fn walk_tree(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base = locals.take("base");
        let mut map = locals.take("map");
        let mutablemapping = world.look_up("collections.abc:MutableMapping").await?;
        let mutablesequence = world.look_up("collections.abc:MutableSequence").await?;
        if map.is_none() {
            map = {
                let new_1 = NewDict::default();
                new_1.put(
                    text("\n"),
                    world
                        .look_up("ruamel.yaml.scalarstring:preserve_literal")
                        .await?,
                );
                new_1.done()
            };
        }
        if world.is_instance(&base, &mutablemapping).await? {
            let mut ch = Val::None;
            let mut each_2 = Each::of(world, &base).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let k = thing_3;
                let v = item(world, &base, &k).await?;
                if world.is_instance(&v, &world.name("builtins:str")?).await? {
                    let mut each_4 = Each::of(world, &map).await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        ch = thing_5;
                        if contains(world, &v, &ch).await? {
                            put_item(
                                world,
                                &base,
                                &k,
                                world
                                    .call(
                                        &item(world, &map, &ch).await?,
                                        "__call__",
                                        Args::new([v.clone()]),
                                    )
                                    .await?,
                            )
                            .await?;
                            break;
                        }
                    }
                } else {
                    call(
                        world,
                        "ruamel.yaml.scalarstring:walk_tree",
                        Args::new([v.clone()]).with("map", map.clone()),
                    )
                    .await?;
                }
            }
        } else if world.is_instance(&base, &mutablesequence).await? {
            let mut ch = Val::None;
            let mut each_6 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([base.clone()])).await?,
            )
            .await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let [part_8, part_9] = unpack(world, &thing_7).await?;
                let idx = part_8;
                let elem = part_9;
                if world
                    .is_instance(&elem, &world.name("builtins:str")?)
                    .await?
                {
                    let mut each_10 = Each::of(world, &map).await?;
                    while let Some(thing_11) = each_10.next(world).await? {
                        ch = thing_11;
                        if contains(world, &elem, &ch).await? {
                            put_item(
                                world,
                                &base,
                                &idx,
                                world
                                    .call(
                                        &item(world, &map, &ch).await?,
                                        "__call__",
                                        Args::new([elem.clone()]),
                                    )
                                    .await?,
                            )
                            .await?;
                            break;
                        }
                    }
                } else {
                    call(
                        world,
                        "ruamel.yaml.scalarstring:walk_tree",
                        Args::new([elem.clone()]).with("map", map.clone()),
                    )
                    .await?;
                }
            }
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "ruamel.yaml.scalarstring:ScalarString.__new__",
        scalar_string_new
    ),
    code!(
        "ruamel.yaml.scalarstring:ScalarString.replace",
        scalar_string_replace
    ),
    code!(
        "ruamel.yaml.scalarstring:ScalarString.anchor",
        scalar_string_anchor
    ),
    code!(
        "ruamel.yaml.scalarstring:ScalarString.yaml_anchor",
        scalar_string_yaml_anchor
    ),
    code!(
        "ruamel.yaml.scalarstring:ScalarString.yaml_set_anchor",
        scalar_string_yaml_set_anchor
    ),
    code!(
        "ruamel.yaml.scalarstring:LiteralScalarString.__new__",
        literal_scalar_string_new
    ),
    code!(
        "ruamel.yaml.scalarstring:FoldedScalarString.__new__",
        folded_scalar_string_new
    ),
    code!(
        "ruamel.yaml.scalarstring:SingleQuotedScalarString.__new__",
        single_quoted_scalar_string_new
    ),
    code!(
        "ruamel.yaml.scalarstring:DoubleQuotedScalarString.__new__",
        double_quoted_scalar_string_new
    ),
    code!(
        "ruamel.yaml.scalarstring:PlainScalarString.__new__",
        plain_scalar_string_new
    ),
    code!(
        "ruamel.yaml.scalarstring:preserve_literal",
        preserve_literal
    ),
    code!("ruamel.yaml.scalarstring:walk_tree", walk_tree),
];
