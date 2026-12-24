//! `ruamel.yaml.serializer` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `ruamel.yaml.serializer:Serializer.__init__`
fn serializer_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let encoding = locals.take("encoding");
        let explicit_start = locals.take("explicit_start");
        let explicit_end = locals.take("explicit_end");
        let version = locals.take("version");
        let tags = locals.take("tags");
        let dumper = locals.take("dumper");
        world.set(&this, "dumper", dumper.clone()).await?;
        if !world.get(&this, "dumper").await?.is_none() {
            let new_1 = this.clone();
            world
                .set(&world.get(&this, "dumper").await?, "_serializer", new_1)
                .await?;
        }
        world.set(&this, "use_encoding", encoding.clone()).await?;
        world
            .set(&this, "use_explicit_start", explicit_start.clone())
            .await?;
        world
            .set(&this, "use_explicit_end", explicit_end.clone())
            .await?;
        if world
            .is_instance(&version, &world.name("builtins:str")?)
            .await?
        {
            world
                .set(
                    &this,
                    "use_version",
                    call(
                        world,
                        "builtins:tuple",
                        Args::new([call(
                            world,
                            "builtins:map",
                            Args::new([
                                world.name("builtins:int")?,
                                world
                                    .call(&version, "split", Args::new([text(".")]))
                                    .await?,
                            ]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?;
        } else {
            world.set(&this, "use_version", version.clone()).await?;
        }
        world.set(&this, "use_tags", tags.clone()).await?;
        world
            .set(&this, "serialized_nodes", NewDict::default().done())
            .await?;
        world
            .set(&this, "anchors", NewDict::default().done())
            .await?;
        world.set(&this, "last_anchor_id", Val::Int(0)).await?;
        world.set(&this, "closed", Val::None).await?;
        world.set(&this, "_templated_id", Val::None).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.serializer:Serializer.emitter`
fn serializer_emitter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([world.get(&this, "dumper").await?, text("typ")]),
                )
                .await?,
            )
            .await?
        {
            return world.get(&this, "dumper.emitter").await;
        }
        world.get(&this, "dumper._emitter").await
    })
}

/// `ruamel.yaml.serializer:Serializer.resolver`
fn serializer_resolver(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([world.get(&this, "dumper").await?, text("typ")]),
                )
                .await?,
            )
            .await?
        {
            world.get(&this, "dumper.resolver").await?;
        }
        world.get(&this, "dumper._resolver").await
    })
}

/// `ruamel.yaml.serializer:Serializer.open`
fn serializer_open(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.get(&this, "closed").await?.is_none() {
            world
                .call(
                    &world.get(&this, "emitter").await?,
                    "emit",
                    Args::new([call(
                        world,
                        "ruamel.yaml.serializer:StreamStartEvent",
                        Args::default().with("encoding", world.get(&this, "use_encoding").await?),
                    )
                    .await?]),
                )
                .await?;
            world.set(&this, "closed", Val::Bool(false)).await?;
        } else if world.is_true(&world.get(&this, "closed").await?).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.serializer:SerializerError",
                    Args::new([text("serializer is closed")]),
                )
                .await?,
            )
            .await);
        } else {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.serializer:SerializerError",
                    Args::new([text("serializer is already opened")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.serializer:Serializer.close`
fn serializer_close(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.get(&this, "closed").await?.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.serializer:SerializerError",
                    Args::new([text("serializer is not opened")]),
                )
                .await?,
            )
            .await);
        } else if !(world.is_true(&world.get(&this, "closed").await?).await?) {
            world
                .call(
                    &world.get(&this, "emitter").await?,
                    "emit",
                    Args::new([call(
                        world,
                        "ruamel.yaml.serializer:StreamEndEvent",
                        Args::default(),
                    )
                    .await?]),
                )
                .await?;
            world.set(&this, "closed", Val::Bool(true)).await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.serializer:Serializer.serialize`
fn serializer_serialize(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        if world
            .is_true(
                &call(
                    world,
                    "ruamel.yaml.serializer:dbg",
                    Args::new([world.look_up("ruamel.yaml.serializer:DBG_NODE").await?]),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "ruamel.yaml.serializer:nprint",
                Args::new([text("Serializing nodes")]),
            )
            .await?;
            world.call(&node, "dump", Args::default()).await?;
        }
        if world.get(&this, "closed").await?.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.serializer:SerializerError",
                    Args::new([text("serializer is not opened")]),
                )
                .await?,
            )
            .await);
        } else if world.is_true(&world.get(&this, "closed").await?).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.serializer:SerializerError",
                    Args::new([text("serializer is closed")]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(
                &world.get(&this, "emitter").await?,
                "emit",
                Args::new([call(
                    world,
                    "ruamel.yaml.serializer:DocumentStartEvent",
                    Args::default()
                        .with("explicit", world.get(&this, "use_explicit_start").await?)
                        .with("version", world.get(&this, "use_version").await?)
                        .with("tags", world.get(&this, "use_tags").await?),
                )
                .await?]),
            )
            .await?;
        world
            .call(&this, "anchor_node", Args::new([node.clone()]))
            .await?;
        world
            .call(
                &this,
                "serialize_node",
                Args::new([node.clone(), Val::None, Val::None]),
            )
            .await?;
        world
            .call(
                &world.get(&this, "emitter").await?,
                "emit",
                Args::new([call(
                    world,
                    "ruamel.yaml.serializer:DocumentEndEvent",
                    Args::default().with("explicit", world.get(&this, "use_explicit_end").await?),
                )
                .await?]),
            )
            .await?;
        world
            .set(&this, "serialized_nodes", NewDict::default().done())
            .await?;
        world
            .set(&this, "anchors", NewDict::default().done())
            .await?;
        world.set(&this, "last_anchor_id", Val::Int(0)).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.serializer:Serializer.anchor_node`
fn serializer_anchor_node(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        if contains(world, &world.get(&this, "anchors").await?, &node).await? {
            if item(world, &world.get(&this, "anchors").await?, &node)
                .await?
                .is_none()
            {
                let new_1 = world
                    .call(&this, "generate_anchor", Args::new([node.clone()]))
                    .await?;
                put_item(world, &world.get(&this, "anchors").await?, &node, new_1).await?;
            }
        } else {
            let mut anchor = Val::None;
            let mut done_2 = block(async {
                if world
                    .is_true(&world.get(&node, "anchor.always_dump").await?)
                    .await?
                {
                    anchor = world.get(&node, "anchor.value").await?;
                }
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
            let new_4 = anchor.clone();
            put_item(world, &world.get(&this, "anchors").await?, &node, new_4).await?;
            if world
                .is_instance(
                    &node,
                    &world.look_up("ruamel.yaml.serializer:SequenceNode").await?,
                )
                .await?
            {
                let mut each_5 = Each::of(world, &world.get(&node, "value").await?).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let item_ = thing_6;
                    world
                        .call(&this, "anchor_node", Args::new([item_.clone()]))
                        .await?;
                }
            } else if world
                .is_instance(
                    &node,
                    &world.look_up("ruamel.yaml.serializer:MappingNode").await?,
                )
                .await?
            {
                let mut each_7 = Each::of(world, &world.get(&node, "value").await?).await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let [part_9, part_10] = unpack(world, &thing_8).await?;
                    let key = part_9;
                    let value = part_10;
                    world
                        .call(&this, "anchor_node", Args::new([key.clone()]))
                        .await?;
                    world
                        .call(&this, "anchor_node", Args::new([value.clone()]))
                        .await?;
                }
            }
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.serializer:Serializer.generate_anchor`
fn serializer_generate_anchor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let mut anchor = Val::None;
        let mut done_1 = block(async {
            anchor = world.get(&node, "anchor.value").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            {
                done_1 = block(async {
                    anchor = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        if anchor.is_none() {
            let own_3 = this.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_3, "last_anchor_id").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_3, "last_anchor_id", new).await?;
            return world
                .call(
                    &world.get(&this, "ANCHOR_TEMPLATE").await?,
                    "format",
                    Args::new([world.get(&this, "last_anchor_id").await?]),
                )
                .await;
        }
        Ok(anchor.clone())
    })
}

/// `ruamel.yaml.serializer:Serializer.serialize_node`
fn serializer_serialize_node(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let parent = locals.take("parent");
        let mut index = locals.take("index");
        let alias = item(world, &world.get(&this, "anchors").await?, &node).await?;
        if contains(world, &world.get(&this, "serialized_nodes").await?, &node).await? {
            let mut node_style = call(
                world,
                "builtins:getattr",
                Args::new([node.clone(), text("style"), Val::None]),
            )
            .await?;
            if !equal(world, &node_style, &text("?")).await? {
                node_style = Val::None;
            }
            world
                .call(
                    &world.get(&this, "emitter").await?,
                    "emit",
                    Args::new([call(
                        world,
                        "ruamel.yaml.serializer:AliasEvent",
                        Args::new([alias.clone()]).with("style", node_style.clone()),
                    )
                    .await?]),
                )
                .await?;
        } else {
            let new_1 = Val::Bool(true);
            put_item(
                world,
                &world.get(&this, "serialized_nodes").await?,
                &node,
                new_1,
            )
            .await?;
            world
                .call(
                    &world.get(&this, "resolver").await?,
                    "descend_resolver",
                    Args::new([parent.clone(), index.clone()]),
                )
                .await?;
            if world
                .is_instance(
                    &node,
                    &world.look_up("ruamel.yaml.serializer:ScalarNode").await?,
                )
                .await?
            {
                let detected_tag = world
                    .call(
                        &world.get(&this, "resolver").await?,
                        "resolve",
                        Args::new([
                            world.look_up("ruamel.yaml.serializer:ScalarNode").await?,
                            world.get(&node, "value").await?,
                            Val::tuple([Val::Bool(true), Val::Bool(false)]),
                        ]),
                    )
                    .await?;
                let default_tag = world
                    .call(
                        &world.get(&this, "resolver").await?,
                        "resolve",
                        Args::new([
                            world.look_up("ruamel.yaml.serializer:ScalarNode").await?,
                            world.get(&node, "value").await?,
                            Val::tuple([Val::Bool(false), Val::Bool(true)]),
                        ]),
                    )
                    .await?;
                let implicit = Val::tuple([
                    Val::Bool(equal(world, &world.get(&node, "ctag").await?, &detected_tag).await?),
                    Val::Bool(equal(world, &world.get(&node, "ctag").await?, &default_tag).await?),
                    world
                        .call(
                            &world.get(&node, "tag").await?,
                            "startswith",
                            Args::new([text("tag:yaml.org,2002:")]),
                        )
                        .await?,
                ]);
                world
                    .call(
                        &world.get(&this, "emitter").await?,
                        "emit",
                        Args::new([call(
                            world,
                            "ruamel.yaml.serializer:ScalarEvent",
                            Args::new([
                                alias.clone(),
                                world.get(&node, "ctag").await?,
                                implicit.clone(),
                                world.get(&node, "value").await?,
                            ])
                            .with("style", world.get(&node, "style").await?)
                            .with("comment", world.get(&node, "comment").await?),
                        )
                        .await?]),
                    )
                    .await?;
            } else if world
                .is_instance(
                    &node,
                    &world.look_up("ruamel.yaml.serializer:SequenceNode").await?,
                )
                .await?
            {
                let implicit = Val::Bool(
                    equal(
                        world,
                        &world.get(&node, "ctag").await?,
                        &world
                            .call(
                                &world.get(&this, "resolver").await?,
                                "resolve",
                                Args::new([
                                    world.look_up("ruamel.yaml.serializer:SequenceNode").await?,
                                    world.get(&node, "value").await?,
                                    Val::Bool(true),
                                ]),
                            )
                            .await?,
                    )
                    .await?,
                );
                let comment = world.get(&node, "comment").await?;
                let mut end_comment = Val::None;
                let mut seq_comment = Val::None;
                if matches!(world.get(&node, "flow_style").await?, Val::Bool(true)) {
                    if world.is_true(&comment).await? {
                        seq_comment = item(world, &comment, &Val::Int(0)).await?;
                    }
                }
                if world.is_true(&comment).await?
                    && (ordered(
                        world,
                        &call(world, "builtins:len", Args::new([comment.clone()])).await?,
                        &Val::Int(2),
                        std::cmp::Ordering::is_gt,
                    )
                    .await?)
                {
                    end_comment = item(world, &comment, &Val::Int(2)).await?;
                } else {
                    end_comment = Val::None;
                }
                world
                    .call(
                        &world.get(&this, "emitter").await?,
                        "emit",
                        Args::new([call(
                            world,
                            "ruamel.yaml.serializer:SequenceStartEvent",
                            Args::new([
                                alias.clone(),
                                world.get(&node, "ctag").await?,
                                implicit.clone(),
                            ])
                            .with("flow_style", world.get(&node, "flow_style").await?)
                            .with("comment", world.get(&node, "comment").await?),
                        )
                        .await?]),
                    )
                    .await?;
                index = Val::Int(0);
                let mut each_2 = Each::of(world, &world.get(&node, "value").await?).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let item_ = thing_3;
                    world
                        .call(
                            &this,
                            "serialize_node",
                            Args::new([item_.clone(), node.clone(), index.clone()]),
                        )
                        .await?;
                    index = change(world, Op::Add, &index, &Val::Int(1)).await?;
                }
                world
                    .call(
                        &world.get(&this, "emitter").await?,
                        "emit",
                        Args::new([call(
                            world,
                            "ruamel.yaml.serializer:SequenceEndEvent",
                            Args::default().with(
                                "comment",
                                list(vec![seq_comment.clone(), end_comment.clone()]),
                            ),
                        )
                        .await?]),
                    )
                    .await?;
            } else if world
                .is_instance(
                    &node,
                    &world.look_up("ruamel.yaml.serializer:MappingNode").await?,
                )
                .await?
            {
                let implicit = Val::Bool(
                    equal(
                        world,
                        &world.get(&node, "ctag").await?,
                        &world
                            .call(
                                &world.get(&this, "resolver").await?,
                                "resolve",
                                Args::new([
                                    world.look_up("ruamel.yaml.serializer:MappingNode").await?,
                                    world.get(&node, "value").await?,
                                    Val::Bool(true),
                                ]),
                            )
                            .await?,
                    )
                    .await?,
                );
                let comment = world.get(&node, "comment").await?;
                let mut end_comment = Val::None;
                let mut map_comment = Val::None;
                if matches!(world.get(&node, "flow_style").await?, Val::Bool(true)) {
                    if world.is_true(&comment).await? {
                        map_comment = item(world, &comment, &Val::Int(0)).await?;
                    }
                }
                if world.is_true(&comment).await?
                    && (ordered(
                        world,
                        &call(world, "builtins:len", Args::new([comment.clone()])).await?,
                        &Val::Int(2),
                        std::cmp::Ordering::is_gt,
                    )
                    .await?)
                {
                    end_comment = item(world, &comment, &Val::Int(2)).await?;
                }
                world
                    .call(
                        &world.get(&this, "emitter").await?,
                        "emit",
                        Args::new([call(
                            world,
                            "ruamel.yaml.serializer:MappingStartEvent",
                            Args::new([
                                alias.clone(),
                                world.get(&node, "ctag").await?,
                                implicit.clone(),
                            ])
                            .with("flow_style", world.get(&node, "flow_style").await?)
                            .with("comment", world.get(&node, "comment").await?)
                            .with(
                                "nr_items",
                                call(
                                    world,
                                    "builtins:len",
                                    Args::new([world.get(&node, "value").await?]),
                                )
                                .await?,
                            ),
                        )
                        .await?]),
                    )
                    .await?;
                let mut each_4 = Each::of(world, &world.get(&node, "value").await?).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let [part_6, part_7] = unpack(world, &thing_5).await?;
                    let key = part_6;
                    let value = part_7;
                    world
                        .call(
                            &this,
                            "serialize_node",
                            Args::new([key.clone(), node.clone(), Val::None]),
                        )
                        .await?;
                    world
                        .call(
                            &this,
                            "serialize_node",
                            Args::new([value.clone(), node.clone(), key.clone()]),
                        )
                        .await?;
                }
                world
                    .call(
                        &world.get(&this, "emitter").await?,
                        "emit",
                        Args::new([call(
                            world,
                            "ruamel.yaml.serializer:MappingEndEvent",
                            Args::default().with(
                                "comment",
                                list(vec![map_comment.clone(), end_comment.clone()]),
                            ),
                        )
                        .await?]),
                    )
                    .await?;
            }
            world
                .call(
                    &world.get(&this, "resolver").await?,
                    "ascend_resolver",
                    Args::default(),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.serializer:templated_id`
fn templated_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        world
            .call(
                &world
                    .get(
                        &world.look_up("ruamel.yaml.serializer:Serializer").await?,
                        "ANCHOR_RE",
                    )
                    .await?,
                "match",
                Args::new([s.clone()]),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "ruamel.yaml.serializer:Serializer.__init__",
        serializer_init
    ),
    code!(
        "ruamel.yaml.serializer:Serializer.emitter",
        serializer_emitter
    ),
    code!(
        "ruamel.yaml.serializer:Serializer.resolver",
        serializer_resolver
    ),
    code!("ruamel.yaml.serializer:Serializer.open", serializer_open),
    code!("ruamel.yaml.serializer:Serializer.close", serializer_close),
    code!(
        "ruamel.yaml.serializer:Serializer.serialize",
        serializer_serialize
    ),
    code!(
        "ruamel.yaml.serializer:Serializer.anchor_node",
        serializer_anchor_node
    ),
    code!(
        "ruamel.yaml.serializer:Serializer.generate_anchor",
        serializer_generate_anchor
    ),
    code!(
        "ruamel.yaml.serializer:Serializer.serialize_node",
        serializer_serialize_node
    ),
    code!("ruamel.yaml.serializer:templated_id", templated_id),
];
