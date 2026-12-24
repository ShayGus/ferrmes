//! `ruamel.yaml.scalarbool` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `ruamel.yaml.scalarbool:ScalarBoolean.__new__`
fn scalar_boolean_new(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let args_ = locals.take("args");
        let kw = locals.take("kw");
        let anchor = world
            .call(&kw, "pop", Args::new([text("anchor"), Val::None]))
            .await?;
        let b = world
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
        if !anchor.is_none() {
            world
                .call(
                    &b,
                    "yaml_set_anchor",
                    Args::new([anchor.clone()]).with("always_dump", Val::Bool(true)),
                )
                .await?;
        }
        Ok(b.clone())
    })
}

/// `ruamel.yaml.scalarbool:ScalarBoolean.anchor`
fn scalar_boolean_anchor(mut locals: Locals) -> BoxFuture<'static, Result> {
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
                                &world.look_up("ruamel.yaml.scalarbool:Anchor").await?,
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
                            &world.look_up("ruamel.yaml.scalarbool:Anchor").await?,
                            "attrib",
                        )
                        .await?,
                    call(world, "ruamel.yaml.scalarbool:Anchor", Args::default()).await?,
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
                        &world.look_up("ruamel.yaml.scalarbool:Anchor").await?,
                        "attrib",
                    )
                    .await?,
            ]),
        )
        .await
    })
}

/// `ruamel.yaml.scalarbool:ScalarBoolean.yaml_anchor`
fn scalar_boolean_yaml_anchor(mut locals: Locals) -> BoxFuture<'static, Result> {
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
                                &world.look_up("ruamel.yaml.scalarbool:Anchor").await?,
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

/// `ruamel.yaml.scalarbool:ScalarBoolean.yaml_set_anchor`
fn scalar_boolean_yaml_set_anchor(mut locals: Locals) -> BoxFuture<'static, Result> {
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

pub(super) static NAMES: Names = &[
    code!(
        "ruamel.yaml.scalarbool:ScalarBoolean.__new__",
        scalar_boolean_new
    ),
    code!(
        "ruamel.yaml.scalarbool:ScalarBoolean.anchor",
        scalar_boolean_anchor
    ),
    code!(
        "ruamel.yaml.scalarbool:ScalarBoolean.yaml_anchor",
        scalar_boolean_yaml_anchor
    ),
    code!(
        "ruamel.yaml.scalarbool:ScalarBoolean.yaml_set_anchor",
        scalar_boolean_yaml_set_anchor
    ),
];
