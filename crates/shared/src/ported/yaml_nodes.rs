//! `ruamel.yaml.nodes` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `ruamel.yaml.nodes:Node.__init__`
fn node_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let tag = locals.take("tag");
        let value = locals.take("value");
        let start_mark = locals.take("start_mark");
        let end_mark = locals.take("end_mark");
        let comment = locals.take("comment");
        let anchor = locals.take("anchor");
        world
            .set(
                &this,
                "ctag",
                if world
                    .is_instance(&tag, &world.look_up("ruamel.yaml.nodes:Tag").await?)
                    .await?
                {
                    tag.clone()
                } else {
                    call(
                        world,
                        "ruamel.yaml.nodes:Tag",
                        Args::default().with("suffix", tag.clone()),
                    )
                    .await?
                },
            )
            .await?;
        world.set(&this, "value", value.clone()).await?;
        world.set(&this, "start_mark", start_mark.clone()).await?;
        world.set(&this, "end_mark", end_mark.clone()).await?;
        world.set(&this, "comment", comment.clone()).await?;
        world.set(&this, "anchor", anchor.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.nodes:Node.tag`
fn node_tag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(if world.get(&this, "ctag").await?.is_none() {
            Val::None
        } else {
            call(
                world,
                "builtins:str",
                Args::new([world.get(&this, "ctag").await?]),
            )
            .await?
        })
    })
}

/// `ruamel.yaml.nodes:Node.tag.setter`
fn node_tag_setter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut val = locals.take("val");
        if world
            .is_instance(&val, &world.name("builtins:str")?)
            .await?
        {
            val = call(
                world,
                "ruamel.yaml.nodes:Tag",
                Args::default().with("suffix", val.clone()),
            )
            .await?;
        }
        world.set(&this, "ctag", val.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.nodes:Node.__repr__`
fn node_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut value = world.get(&this, "value").await?;
        value = call(world, "builtins:repr", Args::new([value.clone()])).await?;
        if !world.get(&this, "anchor").await?.is_none() {
            return Ok({
                let mut shown_1 = String::new();
                shown_1 += &shown(
                    world,
                    &world.get(&this, "__class__.__name__").await?,
                    's',
                    "",
                )
                .await?;
                shown_1.push_str("(tag=");
                shown_1 += &shown(world, &world.get(&this, "tag").await?, 'r', "").await?;
                shown_1.push_str(", anchor=");
                shown_1 += &shown(world, &world.get(&this, "anchor").await?, 'r', "").await?;
                shown_1.push_str(", value=");
                shown_1 += &shown(world, &value, 's', "").await?;
                shown_1.push_str(")");
                Val::from(shown_1)
            });
        }
        Ok({
            let mut shown_2 = String::new();
            shown_2 += &shown(
                world,
                &world.get(&this, "__class__.__name__").await?,
                's',
                "",
            )
            .await?;
            shown_2.push_str("(tag=");
            shown_2 += &shown(world, &world.get(&this, "tag").await?, 'r', "").await?;
            shown_2.push_str(", value=");
            shown_2 += &shown(world, &value, 's', "").await?;
            shown_2.push_str(")");
            Val::from(shown_2)
        })
    })
}

/// `ruamel.yaml.nodes:Node.dump`
fn node_dump(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let indent = locals.take("indent");
        let xx = world.get(&this, "__class__.__name__").await?;
        let xi = op(world, Op::Mul, &text("  "), &indent).await?;
        if world
            .is_instance(
                &world.get(&this, "value").await?,
                &world.name("builtins:str")?,
            )
            .await?
        {
            call(
                world,
                "sys:stdout.write",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1 += &shown(world, &xi, ' ', "").await?;
                    shown_1 += &shown(world, &xx, ' ', "").await?;
                    shown_1.push_str("(tag=");
                    shown_1 += &shown(world, &world.get(&this, "tag").await?, 'r', "").await?;
                    shown_1.push_str(", value=");
                    shown_1 += &shown(world, &world.get(&this, "value").await?, 'r', "").await?;
                    shown_1.push_str(")\n");
                    Val::from(shown_1)
                }]),
            )
            .await?;
            if world.is_true(&world.get(&this, "comment").await?).await? {
                call(
                    world,
                    "sys:stdout.write",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("    ");
                        shown_2 += &shown(world, &xi, ' ', "").await?;
                        shown_2.push_str("comment: ");
                        shown_2 +=
                            &shown(world, &world.get(&this, "comment").await?, ' ', "").await?;
                        shown_2.push_str(")\n");
                        Val::from(shown_2)
                    }]),
                )
                .await?;
            }
            return Ok(Val::None);
        }
        call(
            world,
            "sys:stdout.write",
            Args::new([{
                let mut shown_3 = String::new();
                shown_3 += &shown(world, &xi, ' ', "").await?;
                shown_3 += &shown(world, &xx, ' ', "").await?;
                shown_3.push_str("(tag=");
                shown_3 += &shown(world, &world.get(&this, "tag").await?, 'r', "").await?;
                shown_3.push_str(")\n");
                Val::from(shown_3)
            }]),
        )
        .await?;
        if world.is_true(&world.get(&this, "comment").await?).await? {
            call(
                world,
                "sys:stdout.write",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4.push_str("    ");
                    shown_4 += &shown(world, &xi, ' ', "").await?;
                    shown_4.push_str("comment: ");
                    shown_4 += &shown(world, &world.get(&this, "comment").await?, ' ', "").await?;
                    shown_4.push_str(")\n");
                    Val::from(shown_4)
                }]),
            )
            .await?;
        }
        let mut v1 = Val::None;
        let mut each_5 = Each::of(world, &world.get(&this, "value").await?).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let v = thing_6;
            if world
                .is_instance(&v, &world.name("builtins:tuple")?)
                .await?
            {
                let mut each_7 = Each::of(world, &v).await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    v1 = thing_8;
                    world
                        .call(
                            &v1,
                            "dump",
                            Args::new([op(world, Op::Add, &indent, &Val::Int(1)).await?]),
                        )
                        .await?;
                }
            } else if world
                .is_instance(&v, &world.look_up("ruamel.yaml.nodes:Node").await?)
                .await?
            {
                world
                    .call(
                        &v,
                        "dump",
                        Args::new([op(world, Op::Add, &indent, &Val::Int(1)).await?]),
                    )
                    .await?;
            } else {
                call(
                    world,
                    "sys:stdout.write",
                    Args::new([{
                        let mut shown_9 = String::new();
                        shown_9.push_str("Node value type? ");
                        shown_9 += &shown(
                            world,
                            &call(world, "builtins:type", Args::new([v.clone()])).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_9.push_str("\n");
                        Val::from(shown_9)
                    }]),
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.nodes:ScalarNode.__init__`
fn scalar_node_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let tag = locals.take("tag");
        let value = locals.take("value");
        let start_mark = locals.take("start_mark");
        let end_mark = locals.take("end_mark");
        let style = locals.take("style");
        let comment = locals.take("comment");
        let anchor = locals.take("anchor");
        world
            .call(
                &world.look_up("ruamel.yaml.nodes:Node").await?,
                "__init__",
                Args::new([
                    this.clone(),
                    tag.clone(),
                    value.clone(),
                    start_mark.clone(),
                    end_mark.clone(),
                ])
                .with("comment", comment.clone())
                .with("anchor", anchor.clone()),
            )
            .await?;
        world.set(&this, "style", style.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.nodes:CollectionNode.__init__`
fn collection_node_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let tag = locals.take("tag");
        let value = locals.take("value");
        let start_mark = locals.take("start_mark");
        let end_mark = locals.take("end_mark");
        let flow_style = locals.take("flow_style");
        let comment = locals.take("comment");
        let anchor = locals.take("anchor");
        world
            .call(
                &world.look_up("ruamel.yaml.nodes:Node").await?,
                "__init__",
                Args::new([
                    this.clone(),
                    tag.clone(),
                    value.clone(),
                    start_mark.clone(),
                    end_mark.clone(),
                ])
                .with("comment", comment.clone()),
            )
            .await?;
        world.set(&this, "flow_style", flow_style.clone()).await?;
        world.set(&this, "anchor", anchor.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.nodes:MappingNode.__init__`
fn mapping_node_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let tag = locals.take("tag");
        let value = locals.take("value");
        let start_mark = locals.take("start_mark");
        let end_mark = locals.take("end_mark");
        let flow_style = locals.take("flow_style");
        let comment = locals.take("comment");
        let anchor = locals.take("anchor");
        world
            .call(
                &world.look_up("ruamel.yaml.nodes:CollectionNode").await?,
                "__init__",
                Args::new([
                    this.clone(),
                    tag.clone(),
                    value.clone(),
                    start_mark.clone(),
                    end_mark.clone(),
                    flow_style.clone(),
                    comment.clone(),
                    anchor.clone(),
                ]),
            )
            .await?;
        world.set(&this, "merge", Val::None).await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("ruamel.yaml.nodes:Node.__init__", node_init),
    code!("ruamel.yaml.nodes:Node.tag", node_tag),
    code!("ruamel.yaml.nodes:Node.tag.setter", node_tag_setter),
    code!("ruamel.yaml.nodes:Node.__repr__", node_repr),
    code!("ruamel.yaml.nodes:Node.dump", node_dump),
    code!("ruamel.yaml.nodes:ScalarNode.__init__", scalar_node_init),
    code!(
        "ruamel.yaml.nodes:CollectionNode.__init__",
        collection_node_init
    ),
    code!("ruamel.yaml.nodes:MappingNode.__init__", mapping_node_init),
];
