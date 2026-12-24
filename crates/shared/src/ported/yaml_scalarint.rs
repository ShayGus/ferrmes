//! `ruamel.yaml.scalarint` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `ruamel.yaml.scalarint:ScalarInt.__new__`
fn scalar_int_new(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let args_ = locals.take("args");
        let kw = locals.take("kw");
        let width = world
            .call(&kw, "pop", Args::new([text("width"), Val::None]))
            .await?;
        let underscore = world
            .call(&kw, "pop", Args::new([text("underscore"), Val::None]))
            .await?;
        let anchor = world
            .call(&kw, "pop", Args::new([text("anchor"), Val::None]))
            .await?;
        let v = world
            .call(
                &world.name("builtins:int")?,
                "__new__",
                Args::new([cls.clone()])
                    .all(&args_, world)
                    .await?
                    .all_named(&kw, world)
                    .await?,
            )
            .await?;
        world.set(&v, "_width", width.clone()).await?;
        world.set(&v, "_underscore", underscore.clone()).await?;
        if !anchor.is_none() {
            world
                .call(
                    &v,
                    "yaml_set_anchor",
                    Args::new([anchor.clone()]).with("always_dump", Val::Bool(true)),
                )
                .await?;
        }
        Ok(v.clone())
    })
}

/// `ruamel.yaml.scalarint:ScalarInt.__iadd__`
fn scalar_int_iadd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let a = locals.take("a");
        let x = world
            .call(
                &call(world, "builtins:type", Args::new([this.clone()])).await?,
                "__call__",
                Args::new([op(world, Op::Add, &this, &a).await?]),
            )
            .await?;
        world
            .set(&x, "_width", world.get(&this, "_width").await?)
            .await?;
        world
            .set(
                &x,
                "_underscore",
                if !world.get(&this, "_underscore").await?.is_none() {
                    item(
                        world,
                        &world.get(&this, "_underscore").await?,
                        &slice(world, Val::None, Val::None, Val::None).await?,
                    )
                    .await?
                } else {
                    Val::None
                },
            )
            .await?;
        Ok(x.clone())
    })
}

/// `ruamel.yaml.scalarint:ScalarInt.__ifloordiv__`
fn scalar_int_ifloordiv(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let a = locals.take("a");
        let x = world
            .call(
                &call(world, "builtins:type", Args::new([this.clone()])).await?,
                "__call__",
                Args::new([op(world, Op::Floor, &this, &a).await?]),
            )
            .await?;
        world
            .set(&x, "_width", world.get(&this, "_width").await?)
            .await?;
        world
            .set(
                &x,
                "_underscore",
                if !world.get(&this, "_underscore").await?.is_none() {
                    item(
                        world,
                        &world.get(&this, "_underscore").await?,
                        &slice(world, Val::None, Val::None, Val::None).await?,
                    )
                    .await?
                } else {
                    Val::None
                },
            )
            .await?;
        Ok(x.clone())
    })
}

/// `ruamel.yaml.scalarint:ScalarInt.__imul__`
fn scalar_int_imul(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let a = locals.take("a");
        let x = world
            .call(
                &call(world, "builtins:type", Args::new([this.clone()])).await?,
                "__call__",
                Args::new([op(world, Op::Mul, &this, &a).await?]),
            )
            .await?;
        world
            .set(&x, "_width", world.get(&this, "_width").await?)
            .await?;
        world
            .set(
                &x,
                "_underscore",
                if !world.get(&this, "_underscore").await?.is_none() {
                    item(
                        world,
                        &world.get(&this, "_underscore").await?,
                        &slice(world, Val::None, Val::None, Val::None).await?,
                    )
                    .await?
                } else {
                    Val::None
                },
            )
            .await?;
        Ok(x.clone())
    })
}

/// `ruamel.yaml.scalarint:ScalarInt.__ipow__`
fn scalar_int_ipow(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let a = locals.take("a");
        let x = world
            .call(
                &call(world, "builtins:type", Args::new([this.clone()])).await?,
                "__call__",
                Args::new([op(world, Op::Pow, &this, &a).await?]),
            )
            .await?;
        world
            .set(&x, "_width", world.get(&this, "_width").await?)
            .await?;
        world
            .set(
                &x,
                "_underscore",
                if !world.get(&this, "_underscore").await?.is_none() {
                    item(
                        world,
                        &world.get(&this, "_underscore").await?,
                        &slice(world, Val::None, Val::None, Val::None).await?,
                    )
                    .await?
                } else {
                    Val::None
                },
            )
            .await?;
        Ok(x.clone())
    })
}

/// `ruamel.yaml.scalarint:ScalarInt.__isub__`
fn scalar_int_isub(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let a = locals.take("a");
        let x = world
            .call(
                &call(world, "builtins:type", Args::new([this.clone()])).await?,
                "__call__",
                Args::new([op(world, Op::Sub, &this, &a).await?]),
            )
            .await?;
        world
            .set(&x, "_width", world.get(&this, "_width").await?)
            .await?;
        world
            .set(
                &x,
                "_underscore",
                if !world.get(&this, "_underscore").await?.is_none() {
                    item(
                        world,
                        &world.get(&this, "_underscore").await?,
                        &slice(world, Val::None, Val::None, Val::None).await?,
                    )
                    .await?
                } else {
                    Val::None
                },
            )
            .await?;
        Ok(x.clone())
    })
}

/// `ruamel.yaml.scalarint:ScalarInt.anchor`
fn scalar_int_anchor(mut locals: Locals) -> BoxFuture<'static, Result> {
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
                                &world.look_up("ruamel.yaml.scalarint:Anchor").await?,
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
                            &world.look_up("ruamel.yaml.scalarint:Anchor").await?,
                            "attrib",
                        )
                        .await?,
                    call(world, "ruamel.yaml.scalarint:Anchor", Args::default()).await?,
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
                        &world.look_up("ruamel.yaml.scalarint:Anchor").await?,
                        "attrib",
                    )
                    .await?,
            ]),
        )
        .await
    })
}

/// `ruamel.yaml.scalarint:ScalarInt.yaml_anchor`
fn scalar_int_yaml_anchor(mut locals: Locals) -> BoxFuture<'static, Result> {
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
                                &world.look_up("ruamel.yaml.scalarint:Anchor").await?,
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

/// `ruamel.yaml.scalarint:ScalarInt.yaml_set_anchor`
fn scalar_int_yaml_set_anchor(mut locals: Locals) -> BoxFuture<'static, Result> {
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

/// `ruamel.yaml.scalarint:BinaryInt.__new__`
fn binary_int_new(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let value = locals.take("value");
        let width = locals.take("width");
        let underscore = locals.take("underscore");
        let anchor = locals.take("anchor");
        world
            .call(
                &world.look_up("ruamel.yaml.scalarint:ScalarInt").await?,
                "__new__",
                Args::new([cls.clone(), value.clone()])
                    .with("width", width.clone())
                    .with("underscore", underscore.clone())
                    .with("anchor", anchor.clone()),
            )
            .await
    })
}

/// `ruamel.yaml.scalarint:OctalInt.__new__`
fn octal_int_new(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let value = locals.take("value");
        let width = locals.take("width");
        let underscore = locals.take("underscore");
        let anchor = locals.take("anchor");
        world
            .call(
                &world.look_up("ruamel.yaml.scalarint:ScalarInt").await?,
                "__new__",
                Args::new([cls.clone(), value.clone()])
                    .with("width", width.clone())
                    .with("underscore", underscore.clone())
                    .with("anchor", anchor.clone()),
            )
            .await
    })
}

/// `ruamel.yaml.scalarint:HexInt.__new__`
fn hex_int_new(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let value = locals.take("value");
        let width = locals.take("width");
        let underscore = locals.take("underscore");
        let anchor = locals.take("anchor");
        world
            .call(
                &world.look_up("ruamel.yaml.scalarint:ScalarInt").await?,
                "__new__",
                Args::new([cls.clone(), value.clone()])
                    .with("width", width.clone())
                    .with("underscore", underscore.clone())
                    .with("anchor", anchor.clone()),
            )
            .await
    })
}

/// `ruamel.yaml.scalarint:HexCapsInt.__new__`
fn hex_caps_int_new(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let value = locals.take("value");
        let width = locals.take("width");
        let underscore = locals.take("underscore");
        let anchor = locals.take("anchor");
        world
            .call(
                &world.look_up("ruamel.yaml.scalarint:ScalarInt").await?,
                "__new__",
                Args::new([cls.clone(), value.clone()])
                    .with("width", width.clone())
                    .with("underscore", underscore.clone())
                    .with("anchor", anchor.clone()),
            )
            .await
    })
}

/// `ruamel.yaml.scalarint:DecimalInt.__new__`
fn decimal_int_new(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let value = locals.take("value");
        let width = locals.take("width");
        let underscore = locals.take("underscore");
        let anchor = locals.take("anchor");
        world
            .call(
                &world.look_up("ruamel.yaml.scalarint:ScalarInt").await?,
                "__new__",
                Args::new([cls.clone(), value.clone()])
                    .with("width", width.clone())
                    .with("underscore", underscore.clone())
                    .with("anchor", anchor.clone()),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!("ruamel.yaml.scalarint:ScalarInt.__new__", scalar_int_new),
    code!("ruamel.yaml.scalarint:ScalarInt.__iadd__", scalar_int_iadd),
    code!(
        "ruamel.yaml.scalarint:ScalarInt.__ifloordiv__",
        scalar_int_ifloordiv
    ),
    code!("ruamel.yaml.scalarint:ScalarInt.__imul__", scalar_int_imul),
    code!("ruamel.yaml.scalarint:ScalarInt.__ipow__", scalar_int_ipow),
    code!("ruamel.yaml.scalarint:ScalarInt.__isub__", scalar_int_isub),
    code!("ruamel.yaml.scalarint:ScalarInt.anchor", scalar_int_anchor),
    code!(
        "ruamel.yaml.scalarint:ScalarInt.yaml_anchor",
        scalar_int_yaml_anchor
    ),
    code!(
        "ruamel.yaml.scalarint:ScalarInt.yaml_set_anchor",
        scalar_int_yaml_set_anchor
    ),
    code!("ruamel.yaml.scalarint:BinaryInt.__new__", binary_int_new),
    code!("ruamel.yaml.scalarint:OctalInt.__new__", octal_int_new),
    code!("ruamel.yaml.scalarint:HexInt.__new__", hex_int_new),
    code!("ruamel.yaml.scalarint:HexCapsInt.__new__", hex_caps_int_new),
    code!("ruamel.yaml.scalarint:DecimalInt.__new__", decimal_int_new),
];
