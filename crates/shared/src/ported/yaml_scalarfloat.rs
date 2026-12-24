//! `ruamel.yaml.scalarfloat` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `ruamel.yaml.scalarfloat:ScalarFloat.__new__`
fn scalar_float_new(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let args_ = locals.take("args");
        let kw = locals.take("kw");
        let width = world
            .call(&kw, "pop", Args::new([text("width"), Val::None]))
            .await?;
        let prec = world
            .call(&kw, "pop", Args::new([text("prec"), Val::None]))
            .await?;
        let m_sign = world
            .call(&kw, "pop", Args::new([text("m_sign"), Val::None]))
            .await?;
        let m_lead0 = world
            .call(&kw, "pop", Args::new([text("m_lead0"), Val::Int(0)]))
            .await?;
        let exp = world
            .call(&kw, "pop", Args::new([text("exp"), Val::None]))
            .await?;
        let e_width = world
            .call(&kw, "pop", Args::new([text("e_width"), Val::None]))
            .await?;
        let e_sign = world
            .call(&kw, "pop", Args::new([text("e_sign"), Val::None]))
            .await?;
        let underscore = world
            .call(&kw, "pop", Args::new([text("underscore"), Val::None]))
            .await?;
        let anchor = world
            .call(&kw, "pop", Args::new([text("anchor"), Val::None]))
            .await?;
        let v = world
            .call(
                &world.name("builtins:float")?,
                "__new__",
                Args::new([cls.clone()])
                    .all(&args_, world)
                    .await?
                    .all_named(&kw, world)
                    .await?,
            )
            .await?;
        world.set(&v, "_width", width.clone()).await?;
        world.set(&v, "_prec", prec.clone()).await?;
        world.set(&v, "_m_sign", m_sign.clone()).await?;
        world.set(&v, "_m_lead0", m_lead0.clone()).await?;
        world.set(&v, "_exp", exp.clone()).await?;
        world.set(&v, "_e_width", e_width.clone()).await?;
        world.set(&v, "_e_sign", e_sign.clone()).await?;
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

/// `ruamel.yaml.scalarfloat:ScalarFloat.__iadd__`
fn scalar_float_iadd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let a = locals.take("a");
        op(
            world,
            Op::Add,
            &call(world, "builtins:float", Args::new([this.clone()])).await?,
            &a,
        )
        .await
    })
}

/// `ruamel.yaml.scalarfloat:ScalarFloat.__ifloordiv__`
fn scalar_float_ifloordiv(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let a = locals.take("a");
        op(
            world,
            Op::Floor,
            &call(world, "builtins:float", Args::new([this.clone()])).await?,
            &a,
        )
        .await
    })
}

/// `ruamel.yaml.scalarfloat:ScalarFloat.__imul__`
fn scalar_float_imul(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let a = locals.take("a");
        op(
            world,
            Op::Mul,
            &call(world, "builtins:float", Args::new([this.clone()])).await?,
            &a,
        )
        .await
    })
}

/// `ruamel.yaml.scalarfloat:ScalarFloat.__ipow__`
fn scalar_float_ipow(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let a = locals.take("a");
        op(
            world,
            Op::Pow,
            &call(world, "builtins:float", Args::new([this.clone()])).await?,
            &a,
        )
        .await
    })
}

/// `ruamel.yaml.scalarfloat:ScalarFloat.__isub__`
fn scalar_float_isub(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let a = locals.take("a");
        op(
            world,
            Op::Sub,
            &call(world, "builtins:float", Args::new([this.clone()])).await?,
            &a,
        )
        .await
    })
}

/// `ruamel.yaml.scalarfloat:ScalarFloat.anchor`
fn scalar_float_anchor(mut locals: Locals) -> BoxFuture<'static, Result> {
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
                                &world.look_up("ruamel.yaml.scalarfloat:Anchor").await?,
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
                            &world.look_up("ruamel.yaml.scalarfloat:Anchor").await?,
                            "attrib",
                        )
                        .await?,
                    call(world, "ruamel.yaml.scalarfloat:Anchor", Args::default()).await?,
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
                        &world.look_up("ruamel.yaml.scalarfloat:Anchor").await?,
                        "attrib",
                    )
                    .await?,
            ]),
        )
        .await
    })
}

/// `ruamel.yaml.scalarfloat:ScalarFloat.yaml_anchor`
fn scalar_float_yaml_anchor(mut locals: Locals) -> BoxFuture<'static, Result> {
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
                                &world.look_up("ruamel.yaml.scalarfloat:Anchor").await?,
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

/// `ruamel.yaml.scalarfloat:ScalarFloat.yaml_set_anchor`
fn scalar_float_yaml_set_anchor(mut locals: Locals) -> BoxFuture<'static, Result> {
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

/// `ruamel.yaml.scalarfloat:ScalarFloat.dump`
fn scalar_float_dump(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let out = locals.take("out");
        world
            .call(
                &out,
                "write",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("ScalarFloat(");
                    shown_1 += &shown(world, &this, ' ', "").await?;
                    shown_1.push_str("| w:");
                    shown_1 += &shown(world, &world.get(&this, "_width").await?, ' ', "").await?;
                    shown_1.push_str(", p:");
                    shown_1 += &shown(world, &world.get(&this, "_prec").await?, ' ', "").await?;
                    shown_1.push_str(", s:");
                    shown_1 += &shown(world, &world.get(&this, "_m_sign").await?, ' ', "").await?;
                    shown_1.push_str(", lz:");
                    shown_1 += &shown(world, &world.get(&this, "_m_lead0").await?, ' ', "").await?;
                    shown_1.push_str(", _:");
                    shown_1 +=
                        &shown(world, &world.get(&this, "_underscore").await?, ' ', "").await?;
                    shown_1.push_str("|");
                    shown_1 += &shown(world, &world.get(&this, "_exp").await?, ' ', "").await?;
                    shown_1.push_str(", w:");
                    shown_1 += &shown(world, &world.get(&this, "_e_width").await?, ' ', "").await?;
                    shown_1.push_str(", s:");
                    shown_1 += &shown(world, &world.get(&this, "_e_sign").await?, ' ', "").await?;
                    shown_1.push_str(")\n");
                    Val::from(shown_1)
                }]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.scalarfloat:ExponentialFloat.__new__`
fn exponential_float_new(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let value = locals.take("value");
        let width = locals.take("width");
        let underscore = locals.take("underscore");
        world
            .call(
                &world.look_up("ruamel.yaml.scalarfloat:ScalarFloat").await?,
                "__new__",
                Args::new([cls.clone(), value.clone()])
                    .with("width", width.clone())
                    .with("underscore", underscore.clone()),
            )
            .await
    })
}

/// `ruamel.yaml.scalarfloat:ExponentialCapsFloat.__new__`
fn exponential_caps_float_new(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let value = locals.take("value");
        let width = locals.take("width");
        let underscore = locals.take("underscore");
        world
            .call(
                &world.look_up("ruamel.yaml.scalarfloat:ScalarFloat").await?,
                "__new__",
                Args::new([cls.clone(), value.clone()])
                    .with("width", width.clone())
                    .with("underscore", underscore.clone()),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "ruamel.yaml.scalarfloat:ScalarFloat.__new__",
        scalar_float_new
    ),
    code!(
        "ruamel.yaml.scalarfloat:ScalarFloat.__iadd__",
        scalar_float_iadd
    ),
    code!(
        "ruamel.yaml.scalarfloat:ScalarFloat.__ifloordiv__",
        scalar_float_ifloordiv
    ),
    code!(
        "ruamel.yaml.scalarfloat:ScalarFloat.__imul__",
        scalar_float_imul
    ),
    code!(
        "ruamel.yaml.scalarfloat:ScalarFloat.__ipow__",
        scalar_float_ipow
    ),
    code!(
        "ruamel.yaml.scalarfloat:ScalarFloat.__isub__",
        scalar_float_isub
    ),
    code!(
        "ruamel.yaml.scalarfloat:ScalarFloat.anchor",
        scalar_float_anchor
    ),
    code!(
        "ruamel.yaml.scalarfloat:ScalarFloat.yaml_anchor",
        scalar_float_yaml_anchor
    ),
    code!(
        "ruamel.yaml.scalarfloat:ScalarFloat.yaml_set_anchor",
        scalar_float_yaml_set_anchor
    ),
    code!(
        "ruamel.yaml.scalarfloat:ScalarFloat.dump",
        scalar_float_dump
    ),
    code!(
        "ruamel.yaml.scalarfloat:ExponentialFloat.__new__",
        exponential_float_new
    ),
    code!(
        "ruamel.yaml.scalarfloat:ExponentialCapsFloat.__new__",
        exponential_caps_float_new
    ),
];
