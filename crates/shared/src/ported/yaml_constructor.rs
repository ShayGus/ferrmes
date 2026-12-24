//! `ruamel.yaml.constructor` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `ruamel.yaml.constructor:BaseConstructor.__init__`
fn base_constructor_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let preserve_quotes = locals.take("preserve_quotes");
        let loader = locals.take("loader");
        world.set(&this, "loader", loader.clone()).await?;
        if (!world.get(&this, "loader").await?.is_none())
            && (call(
                world,
                "builtins:getattr",
                Args::new([
                    world.get(&this, "loader").await?,
                    text("_constructor"),
                    Val::None,
                ]),
            )
            .await?
            .is_none())
        {
            let new_1 = this.clone();
            world
                .set(&world.get(&this, "loader").await?, "_constructor", new_1)
                .await?;
        }
        world.set(&this, "loader", loader.clone()).await?;
        world
            .set(&this, "yaml_base_dict_type", world.name("builtins:dict")?)
            .await?;
        world
            .set(&this, "yaml_base_list_type", world.name("builtins:list")?)
            .await?;
        world
            .set(&this, "constructed_objects", NewDict::default().done())
            .await?;
        world
            .set(&this, "recursive_objects", NewDict::default().done())
            .await?;
        world.set(&this, "state_generators", list(vec![])).await?;
        world.set(&this, "deep_construct", Val::Bool(false)).await?;
        world
            .set(&this, "_preserve_quotes", preserve_quotes.clone())
            .await?;
        world
            .set(
                &this,
                "allow_duplicate_keys",
                call(
                    world,
                    "ruamel.yaml.constructor:version_tnf",
                    Args::new([
                        Val::tuple([Val::Int(0), Val::Int(15), Val::Int(1)]),
                        Val::tuple([Val::Int(0), Val::Int(16)]),
                    ]),
                )
                .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.constructor:BaseConstructor.composer`
fn base_constructor_composer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([world.get(&this, "loader").await?, text("typ")]),
                )
                .await?,
            )
            .await?
        {
            return world.get(&this, "loader.composer").await;
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(world.get(&this, "loader._composer").await?));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async {
                    call(
                        world,
                        "sys:stdout.write",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3.push_str("slt ");
                            shown_3 += &shown(
                                world,
                                &call(world, "builtins:type", Args::new([this.clone()])).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_3.push_str("\n");
                            Val::from(shown_3)
                        }]),
                    )
                    .await?;
                    call(
                        world,
                        "sys:stdout.write",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("slc ");
                            shown_4 += &shown(
                                world,
                                &world.get(&this, "loader._composer").await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_4.push_str("\n");
                            Val::from(shown_4)
                        }]),
                    )
                    .await?;
                    call(
                        world,
                        "sys:stdout.write",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5 += &shown(
                                world,
                                &call(world, "builtins:dir", Args::new([this.clone()])).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_5.push_str("\n");
                            Val::from(shown_5)
                        }]),
                    )
                    .await?;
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

/// `ruamel.yaml.constructor:BaseConstructor.resolver`
fn base_constructor_resolver(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([world.get(&this, "loader").await?, text("typ")]),
                )
                .await?,
            )
            .await?
        {
            return world.get(&this, "loader.resolver").await;
        }
        world.get(&this, "loader._resolver").await
    })
}

/// `ruamel.yaml.constructor:BaseConstructor.scanner`
fn base_constructor_scanner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([world.get(&this, "loader").await?, text("typ")]),
                )
                .await?,
            )
            .await?
        {
            return world.get(&this, "loader.scanner").await;
        }
        world.get(&this, "loader._scanner").await
    })
}

/// `ruamel.yaml.constructor:BaseConstructor.check_data`
fn base_constructor_check_data(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.get(&this, "composer").await?,
                "check_node",
                Args::default(),
            )
            .await
    })
}

/// `ruamel.yaml.constructor:BaseConstructor.get_data`
fn base_constructor_get_data(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "composer").await?,
                        "check_node",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            return world
                .call(
                    &this,
                    "construct_document",
                    Args::new([world
                        .call(
                            &world.get(&this, "composer").await?,
                            "get_node",
                            Args::default(),
                        )
                        .await?]),
                )
                .await;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.constructor:BaseConstructor.get_single_data`
fn base_constructor_get_single_data(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = world
            .call(
                &world.get(&this, "composer").await?,
                "get_single_node",
                Args::default(),
            )
            .await?;
        if !node.is_none() {
            return world
                .call(&this, "construct_document", Args::new([node.clone()]))
                .await;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.constructor:BaseConstructor.construct_document`
fn base_constructor_construct_document(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let data = world
            .call(&this, "construct_object", Args::new([node.clone()]))
            .await?;
        let mut generator = Val::None;
        let mut _dummy = Val::None;
        while world
            .is_true(
                &call(
                    world,
                    "builtins:bool",
                    Args::new([world.get(&this, "state_generators").await?]),
                )
                .await?,
            )
            .await?
        {
            let state_generators = world.get(&this, "state_generators").await?;
            world.set(&this, "state_generators", list(vec![])).await?;
            let mut each_1 = Each::of(world, &state_generators).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                generator = thing_2;
                let mut each_3 = Each::of(world, &generator).await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    _dummy = thing_4;
                }
            }
        }
        world
            .set(&this, "constructed_objects", NewDict::default().done())
            .await?;
        world
            .set(&this, "recursive_objects", NewDict::default().done())
            .await?;
        world.set(&this, "deep_construct", Val::Bool(false)).await?;
        Ok(data.clone())
    })
}

/// `ruamel.yaml.constructor:BaseConstructor.construct_object`
fn base_constructor_construct_object(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let deep = locals.take("deep");
        if contains(
            world,
            &world.get(&this, "constructed_objects").await?,
            &node,
        )
        .await?
        {
            return item(
                world,
                &world.get(&this, "constructed_objects").await?,
                &node,
            )
            .await;
        }
        let mut old_deep = Val::None;
        if world.is_true(&deep).await? {
            old_deep = world.get(&this, "deep_construct").await?;
            world.set(&this, "deep_construct", Val::Bool(true)).await?;
        }
        if contains(world, &world.get(&this, "recursive_objects").await?, &node).await? {
            return item(world, &world.get(&this, "recursive_objects").await?, &node).await;
        }
        let new_1 = Val::None;
        put_item(
            world,
            &world.get(&this, "recursive_objects").await?,
            &node,
            new_1,
        )
        .await?;
        let data = world
            .call(
                &this,
                "construct_non_recursive_object",
                Args::new([node.clone()]),
            )
            .await?;
        let new_2 = data.clone();
        put_item(
            world,
            &world.get(&this, "constructed_objects").await?,
            &node,
            new_2,
        )
        .await?;
        remove_item(world, &world.get(&this, "recursive_objects").await?, &node).await?;
        if world.is_true(&deep).await? {
            world.set(&this, "deep_construct", old_deep.clone()).await?;
        }
        Ok(data.clone())
    })
}

/// `ruamel.yaml.constructor:BaseConstructor.construct_non_recursive_object`
fn base_constructor_construct_non_recursive_object(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let mut tag = locals.take("tag");
        let mut constructor = Val::None;
        let mut tag_suffix = Val::None;
        if tag.is_none() {
            tag = world.get(&node, "tag").await?;
        }
        if contains(world, &world.get(&this, "yaml_constructors").await?, &tag).await? {
            constructor = item(world, &world.get(&this, "yaml_constructors").await?, &tag).await?;
        } else {
            let mut each_1 =
                Each::of(world, &world.get(&this, "yaml_multi_constructors").await?).await?;
            let is_ended_4 = 'whole_3: {
                while let Some(thing_2) = each_1.next(world).await? {
                    let tag_prefix = thing_2;
                    if world
                        .is_true(
                            &world
                                .call(&tag, "startswith", Args::new([tag_prefix.clone()]))
                                .await?,
                        )
                        .await?
                    {
                        tag_suffix = item(
                            world,
                            &tag,
                            &slice(
                                world,
                                call(world, "builtins:len", Args::new([tag_prefix.clone()]))
                                    .await?,
                                Val::None,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?;
                        constructor = item(
                            world,
                            &world.get(&this, "yaml_multi_constructors").await?,
                            &tag_prefix,
                        )
                        .await?;
                        break 'whole_3 false;
                    }
                }
                true
            };
            if is_ended_4 {
                if contains(
                    world,
                    &world.get(&this, "yaml_multi_constructors").await?,
                    &Val::None,
                )
                .await?
                {
                    tag_suffix = tag.clone();
                    constructor = item(
                        world,
                        &world.get(&this, "yaml_multi_constructors").await?,
                        &Val::None,
                    )
                    .await?;
                } else if contains(
                    world,
                    &world.get(&this, "yaml_constructors").await?,
                    &Val::None,
                )
                .await?
                {
                    constructor = item(
                        world,
                        &world.get(&this, "yaml_constructors").await?,
                        &Val::None,
                    )
                    .await?;
                } else if world
                    .is_instance(
                        &node,
                        &world.look_up("ruamel.yaml.constructor:ScalarNode").await?,
                    )
                    .await?
                {
                    constructor = world.get(&this, "__class__.construct_scalar").await?;
                } else if world
                    .is_instance(
                        &node,
                        &world
                            .look_up("ruamel.yaml.constructor:SequenceNode")
                            .await?,
                    )
                    .await?
                {
                    constructor = world.get(&this, "__class__.construct_sequence").await?;
                } else if world
                    .is_instance(
                        &node,
                        &world.look_up("ruamel.yaml.constructor:MappingNode").await?,
                    )
                    .await?
                {
                    constructor = world.get(&this, "__class__.construct_mapping").await?;
                }
            }
        }
        let mut data = Val::None;
        if tag_suffix.is_none() {
            data = world
                .call(
                    &constructor,
                    "__call__",
                    Args::new([this.clone(), node.clone()]),
                )
                .await?;
        } else {
            data = world
                .call(
                    &constructor,
                    "__call__",
                    Args::new([this.clone(), tag_suffix.clone(), node.clone()]),
                )
                .await?;
        }
        if world
            .is_instance(&data, &world.look_up("types:GeneratorType").await?)
            .await?
        {
            let generator = data.clone();
            data = call(world, "builtins:next", Args::new([generator.clone()])).await?;
            if world
                .is_true(&world.get(&this, "deep_construct").await?)
                .await?
            {
                let mut each_5 = Each::of(world, &generator).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let _dummy = thing_6;
                }
            } else {
                world
                    .call(
                        &world.get(&this, "state_generators").await?,
                        "append",
                        Args::new([generator.clone()]),
                    )
                    .await?;
            }
        }
        Ok(data.clone())
    })
}

/// `ruamel.yaml.constructor:BaseConstructor.construct_scalar`
fn base_constructor_construct_scalar(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let node = locals.take("node");
        if !(world
            .is_instance(
                &node,
                &world.look_up("ruamel.yaml.constructor:ScalarNode").await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.constructor:ConstructorError",
                    Args::new([
                        Val::None,
                        Val::None,
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("expected a scalar node, but found ");
                            shown_1 +=
                                &shown(world, &world.get(&node, "id").await?, 's', "").await?;
                            Val::from(shown_1)
                        },
                        world.get(&node, "start_mark").await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        world.get(&node, "value").await
    })
}

/// `ruamel.yaml.constructor:BaseConstructor.construct_sequence`
fn base_constructor_construct_sequence(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let deep = locals.take("deep");
        if !(world
            .is_instance(
                &node,
                &world
                    .look_up("ruamel.yaml.constructor:SequenceNode")
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.constructor:ConstructorError",
                    Args::new([
                        Val::None,
                        Val::None,
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("expected a sequence node, but found ");
                            shown_1 +=
                                &shown(world, &world.get(&node, "id").await?, 's', "").await?;
                            Val::from(shown_1)
                        },
                        world.get(&node, "start_mark").await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        Ok(list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(world, &world.get(&node, "value").await?).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let child = thing_4;
                all_2.push(
                    world
                        .call(
                            &this,
                            "construct_object",
                            Args::new([child.clone()]).with("deep", deep.clone()),
                        )
                        .await?,
                );
            }
            all_2
        }))
    })
}

/// `ruamel.yaml.constructor:BaseConstructor.construct_mapping`
fn base_constructor_construct_mapping(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let deep = locals.take("deep");
        if !(world
            .is_instance(
                &node,
                &world.look_up("ruamel.yaml.constructor:MappingNode").await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.constructor:ConstructorError",
                    Args::new([
                        Val::None,
                        Val::None,
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("expected a mapping node, but found ");
                            shown_1 +=
                                &shown(world, &world.get(&node, "id").await?, 's', "").await?;
                            Val::from(shown_1)
                        },
                        world.get(&node, "start_mark").await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        let total_mapping = world
            .call(&this, "yaml_base_dict_type", Args::default())
            .await?;
        let mut todo = Val::None;
        if !call(
            world,
            "builtins:getattr",
            Args::new([node.clone(), text("merge"), Val::None]),
        )
        .await?
        .is_none()
        {
            todo = list(vec![
                Val::tuple([world.get(&node, "merge").await?, Val::Bool(false)]),
                Val::tuple([world.get(&node, "value").await?, Val::Bool(false)]),
            ]);
        } else {
            todo = list(vec![Val::tuple([
                world.get(&node, "value").await?,
                Val::Bool(true),
            ])]);
        }
        let mut key_node = Val::None;
        let mut value_node = Val::None;
        let mut key = Val::None;
        let mut value = Val::None;
        let mut each_2 = Each::of(world, &todo).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5] = unpack(world, &thing_3).await?;
            let values = part_4;
            let check = part_5;
            let mapping = world
                .call(&this, "yaml_base_dict_type", Args::default())
                .await?;
            let mut each_6 = Each::of(world, &values).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let [part_8, part_9] = unpack(world, &thing_7).await?;
                key_node = part_8;
                value_node = part_9;
                key = world
                    .call(
                        &this,
                        "construct_object",
                        Args::new([key_node.clone()]).with("deep", Val::Bool(true)),
                    )
                    .await?;
                if !(world
                    .is_instance(
                        &key,
                        &world.look_up("ruamel.yaml.constructor:Hashable").await?,
                    )
                    .await?)
                {
                    if world
                        .is_instance(&key, &world.name("builtins:list")?)
                        .await?
                    {
                        key = call(world, "builtins:tuple", Args::new([key.clone()])).await?;
                    }
                }
                if !(world
                    .is_instance(
                        &key,
                        &world.look_up("ruamel.yaml.constructor:Hashable").await?,
                    )
                    .await?)
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "ruamel.yaml.constructor:ConstructorError",
                            Args::new([
                                text("while constructing a mapping"),
                                world.get(&node, "start_mark").await?,
                                text("found unhashable key"),
                                world.get(&key_node, "start_mark").await?,
                            ]),
                        )
                        .await?,
                    )
                    .await);
                }
                value = world
                    .call(
                        &this,
                        "construct_object",
                        Args::new([value_node.clone()]).with("deep", deep.clone()),
                    )
                    .await?;
                if world.is_true(&check).await? {
                    if world
                        .is_true(
                            &world
                                .call(
                                    &this,
                                    "check_mapping_key",
                                    Args::new([
                                        node.clone(),
                                        key_node.clone(),
                                        mapping.clone(),
                                        key.clone(),
                                        value.clone(),
                                    ]),
                                )
                                .await?,
                        )
                        .await?
                    {
                        put_item(world, &mapping, &key, value.clone()).await?;
                    }
                } else {
                    put_item(world, &mapping, &key, value.clone()).await?;
                }
            }
            world
                .call(&total_mapping, "update", Args::new([mapping.clone()]))
                .await?;
        }
        Ok(total_mapping.clone())
    })
}

/// `ruamel.yaml.constructor:BaseConstructor.check_mapping_key`
fn base_constructor_check_mapping_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let key_node = locals.take("key_node");
        let mapping = locals.take("mapping");
        let key = locals.take("key");
        let value = locals.take("value");
        if contains(world, &mapping, &key).await? {
            if !(world
                .is_true(&world.get(&this, "allow_duplicate_keys").await?)
                .await?)
            {
                let mk = world
                    .call(&mapping, "get", Args::new([key.clone()]))
                    .await?;
                let args_ = list(vec![
                    text("while constructing a mapping"),
                    world.get(&node, "start_mark").await?,
                    {
                        let mut shown_1 = String::new();
                        shown_1.push_str("found duplicate key \"");
                        shown_1 += &shown(world, &key, ' ', "").await?;
                        shown_1.push_str("\" with value \"");
                        shown_1 += &shown(world, &value, ' ', "").await?;
                        shown_1.push_str("\" (original value: \"");
                        shown_1 += &shown(world, &mk, ' ', "").await?;
                        shown_1.push_str("\")");
                        Val::from(shown_1)
                    },
                    world.get(&key_node, "start_mark").await?,
                    {
                        let mut shown_2 = String::new();
                        shown_2.push_str("\n                    To suppress this check see:\n                        ");
                        shown_2 += &shown(
                            world,
                            &world.look_up("ruamel.yaml.constructor:DUPKEY_URL").await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_2.push_str("\n                    ");
                        Val::from(shown_2)
                    },
                    text(
                        "                    Duplicate keys will become an error in future releases, and are errors\n                    by default when using the new API.\n                    ",
                    ),
                ]);
                if world.get(&this, "allow_duplicate_keys").await?.is_none() {
                    call(
                        world,
                        "warnings:warn",
                        Args::new([call(
                            world,
                            "ruamel.yaml.constructor:DuplicateKeyFutureWarning",
                            Args::default().all(&args_, world).await?,
                        )
                        .await?])
                        .with("stacklevel", Val::Int(1)),
                    )
                    .await?;
                } else {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "ruamel.yaml.constructor:DuplicateKeyError",
                            Args::default().all(&args_, world).await?,
                        )
                        .await?,
                    )
                    .await);
                }
            }
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(true))
    })
}

/// `ruamel.yaml.constructor:BaseConstructor.check_set_key`
fn base_constructor_check_set_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let key_node = locals.take("key_node");
        let setting = locals.take("setting");
        let key = locals.take("key");
        if contains(world, &setting, &key).await? {
            if !(world
                .is_true(&world.get(&this, "allow_duplicate_keys").await?)
                .await?)
            {
                let args_ = list(vec![
                    text("while constructing a set"),
                    world.get(&node, "start_mark").await?,
                    {
                        let mut shown_1 = String::new();
                        shown_1.push_str("found duplicate key \"");
                        shown_1 += &shown(world, &key, ' ', "").await?;
                        shown_1.push_str("\"");
                        Val::from(shown_1)
                    },
                    world.get(&key_node, "start_mark").await?,
                    {
                        let mut shown_2 = String::new();
                        shown_2.push_str("\n                    To suppress this check see:\n                        ");
                        shown_2 += &shown(
                            world,
                            &world.look_up("ruamel.yaml.constructor:DUPKEY_URL").await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_2.push_str("\n                    ");
                        Val::from(shown_2)
                    },
                    text(
                        "                    Duplicate keys will become an error in future releases, and are errors\n                    by default when using the new API.\n                    ",
                    ),
                ]);
                if world.get(&this, "allow_duplicate_keys").await?.is_none() {
                    call(
                        world,
                        "warnings:warn",
                        Args::new([call(
                            world,
                            "ruamel.yaml.constructor:DuplicateKeyFutureWarning",
                            Args::default().all(&args_, world).await?,
                        )
                        .await?])
                        .with("stacklevel", Val::Int(1)),
                    )
                    .await?;
                } else {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "ruamel.yaml.constructor:DuplicateKeyError",
                            Args::default().all(&args_, world).await?,
                        )
                        .await?,
                    )
                    .await);
                }
            }
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.constructor:BaseConstructor.construct_pairs`
fn base_constructor_construct_pairs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let deep = locals.take("deep");
        if !(world
            .is_instance(
                &node,
                &world.look_up("ruamel.yaml.constructor:MappingNode").await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.constructor:ConstructorError",
                    Args::new([
                        Val::None,
                        Val::None,
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("expected a mapping node, but found ");
                            shown_1 +=
                                &shown(world, &world.get(&node, "id").await?, 's', "").await?;
                            Val::from(shown_1)
                        },
                        world.get(&node, "start_mark").await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        let pairs = list(vec![]);
        let mut each_2 = Each::of(world, &world.get(&node, "value").await?).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5] = unpack(world, &thing_3).await?;
            let key_node = part_4;
            let value_node = part_5;
            let key = world
                .call(
                    &this,
                    "construct_object",
                    Args::new([key_node.clone()]).with("deep", deep.clone()),
                )
                .await?;
            let value = world
                .call(
                    &this,
                    "construct_object",
                    Args::new([value_node.clone()]).with("deep", deep.clone()),
                )
                .await?;
            world
                .call(
                    &pairs,
                    "append",
                    Args::new([Val::tuple([key.clone(), value.clone()])]),
                )
                .await?;
        }
        Ok(pairs.clone())
    })
}

/// `ruamel.yaml.constructor:BaseConstructor.add_constructor`
fn base_constructor_add_constructor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let mut tag = locals.take("tag");
        let constructor = locals.take("constructor");
        if world
            .is_instance(&tag, &world.look_up("ruamel.yaml.constructor:Tag").await?)
            .await?
        {
            tag = call(world, "builtins:str", Args::new([tag.clone()])).await?;
        }
        if !contains(
            world,
            &world.get(&cls, "__dict__").await?,
            &text("yaml_constructors"),
        )
        .await?
        {
            world
                .set(
                    &cls,
                    "yaml_constructors",
                    world
                        .call(
                            &world.get(&cls, "yaml_constructors").await?,
                            "copy",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
        }
        let ret_val = world
            .call(
                &world.get(&cls, "yaml_constructors").await?,
                "get",
                Args::new([tag.clone(), Val::None]),
            )
            .await?;
        let new_1 = constructor.clone();
        put_item(
            world,
            &world.get(&cls, "yaml_constructors").await?,
            &tag,
            new_1,
        )
        .await?;
        Ok(ret_val.clone())
    })
}

/// `ruamel.yaml.constructor:BaseConstructor.add_multi_constructor`
fn base_constructor_add_multi_constructor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let tag_prefix = locals.take("tag_prefix");
        let multi_constructor = locals.take("multi_constructor");
        if !contains(
            world,
            &world.get(&cls, "__dict__").await?,
            &text("yaml_multi_constructors"),
        )
        .await?
        {
            world
                .set(
                    &cls,
                    "yaml_multi_constructors",
                    world
                        .call(
                            &world.get(&cls, "yaml_multi_constructors").await?,
                            "copy",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
        }
        let new_1 = multi_constructor.clone();
        put_item(
            world,
            &world.get(&cls, "yaml_multi_constructors").await?,
            &tag_prefix,
            new_1,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.constructor:BaseConstructor.add_default_constructor`
fn base_constructor_add_default_constructor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let mut tag = locals.take("tag");
        let mut method = locals.take("method");
        let tag_base = locals.take("tag_base");
        if !(world
            .is_true(
                &world
                    .call(&tag, "startswith", Args::new([text("tag:")]))
                    .await?,
            )
            .await?)
        {
            if method.is_none() {
                method = op(world, Op::Add, &text("construct_yaml_"), &tag).await?;
            }
            tag = op(world, Op::Add, &tag_base, &tag).await?;
        }
        world
            .call(
                &cls,
                "add_constructor",
                Args::new([
                    tag.clone(),
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([cls.clone(), method.clone()]),
                    )
                    .await?,
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.constructor:SafeConstructor.construct_scalar`
fn safe_constructor_construct_scalar(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        if world
            .is_instance(
                &node,
                &world.look_up("ruamel.yaml.constructor:MappingNode").await?,
            )
            .await?
        {
            let mut each_1 = Each::of(world, &world.get(&node, "value").await?).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let [part_3, part_4] = unpack(world, &thing_2).await?;
                let key_node = part_3;
                let value_node = part_4;
                if equal(
                    world,
                    &world.get(&key_node, "tag").await?,
                    &text("tag:yaml.org,2002:value"),
                )
                .await?
                {
                    return world
                        .call(&this, "construct_scalar", Args::new([value_node.clone()]))
                        .await;
                }
            }
        }
        world
            .call(
                &world
                    .look_up("ruamel.yaml.constructor:BaseConstructor")
                    .await?,
                "construct_scalar",
                Args::new([this.clone(), node.clone()]),
            )
            .await
    })
}

/// `ruamel.yaml.constructor:SafeConstructor.flatten_mapping`
fn safe_constructor_flatten_mapping(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let merge = list(vec![]);
        let mut index = Val::Int(0);
        let mut args_ = Val::None;
        let mut submerge = Val::None;
        let mut subnode = Val::None;
        let mut value = Val::None;
        while ordered(
            world,
            &index,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&node, "value").await?]),
            )
            .await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let [part_1, part_2] = unpack(
                world,
                &item(world, &world.get(&node, "value").await?, &index).await?,
            )
            .await?;
            let key_node = part_1;
            let value_node = part_2;
            if equal(
                world,
                &world.get(&key_node, "tag").await?,
                &text("tag:yaml.org,2002:merge"),
            )
            .await?
            {
                if world.is_true(&merge).await? {
                    if world
                        .is_true(&world.get(&this, "allow_duplicate_keys").await?)
                        .await?
                    {
                        remove_item(world, &world.get(&node, "value").await?, &index).await?;
                        index = change(world, Op::Add, &index, &Val::Int(1)).await?;
                        continue;
                    }
                    args_ = list(vec![
                        text("while constructing a mapping"),
                        world.get(&node, "start_mark").await?,
                        text("found duplicate merge key \"<<\""),
                        world.get(&key_node, "start_mark").await?,
                        text(
                            "                        Duplicate merge keys are never allowed, not even when\n                        `.allow_duplicate_keys` is set to True\n                        ",
                        ),
                    ]);
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "ruamel.yaml.constructor:DuplicateKeyError",
                            Args::default().all(&args_, world).await?,
                        )
                        .await?,
                    )
                    .await);
                }
                remove_item(world, &world.get(&node, "value").await?, &index).await?;
                if world
                    .is_instance(
                        &value_node,
                        &world.look_up("ruamel.yaml.constructor:MappingNode").await?,
                    )
                    .await?
                {
                    world
                        .call(&this, "flatten_mapping", Args::new([value_node.clone()]))
                        .await?;
                    world
                        .call(
                            &merge,
                            "extend",
                            Args::new([world.get(&value_node, "value").await?]),
                        )
                        .await?;
                } else if world
                    .is_instance(
                        &value_node,
                        &world
                            .look_up("ruamel.yaml.constructor:SequenceNode")
                            .await?,
                    )
                    .await?
                {
                    submerge = list(vec![]);
                    let mut each_3 =
                        Each::of(world, &world.get(&value_node, "value").await?).await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        subnode = thing_4;
                        if !(world
                            .is_instance(
                                &subnode,
                                &world.look_up("ruamel.yaml.constructor:MappingNode").await?,
                            )
                            .await?)
                        {
                            return Err(raised(
                                world,
                                &call(
                                    world,
                                    "ruamel.yaml.constructor:ConstructorError",
                                    Args::new([
                                        text("while constructing a mapping"),
                                        world.get(&node, "start_mark").await?,
                                        {
                                            let mut shown_5 = String::new();
                                            shown_5.push_str(
                                                "expected a mapping for merging, but found ",
                                            );
                                            shown_5 += &shown(
                                                world,
                                                &world.get(&subnode, "id").await?,
                                                's',
                                                "",
                                            )
                                            .await?;
                                            Val::from(shown_5)
                                        },
                                        world.get(&subnode, "start_mark").await?,
                                    ]),
                                )
                                .await?,
                            )
                            .await);
                        }
                        world
                            .call(&this, "flatten_mapping", Args::new([subnode.clone()]))
                            .await?;
                        world
                            .call(
                                &submerge,
                                "append",
                                Args::new([world.get(&subnode, "value").await?]),
                            )
                            .await?;
                    }
                    world.call(&submerge, "reverse", Args::default()).await?;
                    let mut each_6 = Each::of(world, &submerge).await?;
                    while let Some(thing_7) = each_6.next(world).await? {
                        value = thing_7;
                        world
                            .call(&merge, "extend", Args::new([value.clone()]))
                            .await?;
                    }
                } else {
                    return Err(raised(world, &call(world, "ruamel.yaml.constructor:ConstructorError", Args::new([text("while constructing a mapping"), world.get(&node, "start_mark").await?, { let mut shown_8 = String::new();
shown_8.push_str("expected a mapping or list of mappings for merging, but found ");
shown_8 += &shown(world, &world.get(&value_node, "id").await?, 's', "").await?;
Val::from(shown_8) }, world.get(&value_node, "start_mark").await?])).await?).await);
                }
            } else if equal(
                world,
                &world.get(&key_node, "tag").await?,
                &text("tag:yaml.org,2002:value"),
            )
            .await?
            {
                world
                    .set(&key_node, "tag", text("tag:yaml.org,2002:str"))
                    .await?;
                index = change(world, Op::Add, &index, &Val::Int(1)).await?;
            } else {
                index = change(world, Op::Add, &index, &Val::Int(1)).await?;
            }
        }
        if world
            .is_true(&call(world, "builtins:bool", Args::new([merge.clone()])).await?)
            .await?
        {
            world.set(&node, "merge", merge.clone()).await?;
            world
                .set(
                    &node,
                    "value",
                    op(world, Op::Add, &merge, &world.get(&node, "value").await?).await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.constructor:SafeConstructor.construct_mapping`
fn safe_constructor_construct_mapping(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let deep = locals.take("deep");
        if world
            .is_instance(
                &node,
                &world.look_up("ruamel.yaml.constructor:MappingNode").await?,
            )
            .await?
        {
            world
                .call(&this, "flatten_mapping", Args::new([node.clone()]))
                .await?;
        }
        world
            .call(
                &world
                    .look_up("ruamel.yaml.constructor:BaseConstructor")
                    .await?,
                "construct_mapping",
                Args::new([this.clone(), node.clone()]).with("deep", deep.clone()),
            )
            .await
    })
}

/// `ruamel.yaml.constructor:SafeConstructor.construct_yaml_null`
fn safe_constructor_construct_yaml_null(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        world
            .call(&this, "construct_scalar", Args::new([node.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.constructor:SafeConstructor.construct_yaml_bool`
fn safe_constructor_construct_yaml_bool(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let value = world
            .call(&this, "construct_scalar", Args::new([node.clone()]))
            .await?;
        item(
            world,
            &world.get(&this, "bool_values").await?,
            &world.call(&value, "lower", Args::default()).await?,
        )
        .await
    })
}

/// `ruamel.yaml.constructor:SafeConstructor.construct_yaml_int`
fn safe_constructor_construct_yaml_int(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let mut value_s = world
            .call(&this, "construct_scalar", Args::new([node.clone()]))
            .await?;
        value_s = world
            .call(&value_s, "replace", Args::new([text("_"), text("")]))
            .await?;
        let mut sign = Val::Int(1);
        if equal(
            world,
            &item(world, &value_s, &Val::Int(0)).await?,
            &text("-"),
        )
        .await?
        {
            sign = Val::Int(-1);
        }
        if contains(
            world,
            &text("+-"),
            &item(world, &value_s, &Val::Int(0)).await?,
        )
        .await?
        {
            value_s = item(
                world,
                &value_s,
                &slice(world, Val::Int(1), Val::None, Val::None).await?,
            )
            .await?;
        }
        if equal(world, &value_s, &text("0")).await? {
            return Ok(Val::Int(0));
        } else if world
            .is_true(
                &world
                    .call(&value_s, "startswith", Args::new([text("0b")]))
                    .await?,
            )
            .await?
        {
            return op(
                world,
                Op::Mul,
                &sign,
                &call(
                    world,
                    "builtins:int",
                    Args::new([
                        item(
                            world,
                            &value_s,
                            &slice(world, Val::Int(2), Val::None, Val::None).await?,
                        )
                        .await?,
                        Val::Int(2),
                    ]),
                )
                .await?,
            )
            .await;
        } else if world
            .is_true(
                &world
                    .call(&value_s, "startswith", Args::new([text("0x")]))
                    .await?,
            )
            .await?
        {
            return op(
                world,
                Op::Mul,
                &sign,
                &call(
                    world,
                    "builtins:int",
                    Args::new([
                        item(
                            world,
                            &value_s,
                            &slice(world, Val::Int(2), Val::None, Val::None).await?,
                        )
                        .await?,
                        Val::Int(16),
                    ]),
                )
                .await?,
            )
            .await;
        } else if world
            .is_true(
                &world
                    .call(&value_s, "startswith", Args::new([text("0o")]))
                    .await?,
            )
            .await?
        {
            return op(
                world,
                Op::Mul,
                &sign,
                &call(
                    world,
                    "builtins:int",
                    Args::new([
                        item(
                            world,
                            &value_s,
                            &slice(world, Val::Int(2), Val::None, Val::None).await?,
                        )
                        .await?,
                        Val::Int(8),
                    ]),
                )
                .await?,
            )
            .await;
        } else if (equal(
            world,
            &world.get(&this, "resolver.processing_version").await?,
            &Val::tuple([Val::Int(1), Val::Int(1)]),
        )
        .await?)
            && (equal(
                world,
                &item(world, &value_s, &Val::Int(0)).await?,
                &text("0"),
            )
            .await?)
        {
            return op(
                world,
                Op::Mul,
                &sign,
                &call(
                    world,
                    "builtins:int",
                    Args::new([value_s.clone(), Val::Int(8)]),
                )
                .await?,
            )
            .await;
        } else if (equal(
            world,
            &world.get(&this, "resolver.processing_version").await?,
            &Val::tuple([Val::Int(1), Val::Int(1)]),
        )
        .await?)
            && (contains(world, &value_s, &text(":")).await?)
        {
            let digits = list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(&value_s, "split", Args::new([text(":")]))
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let part = thing_3;
                    all_1.push(call(world, "builtins:int", Args::new([part.clone()])).await?);
                }
                all_1
            });
            world.call(&digits, "reverse", Args::default()).await?;
            let mut base = Val::Int(1);
            let mut value = Val::Int(0);
            let mut each_4 = Each::of(world, &digits).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let digit = thing_5;
                value = change(
                    world,
                    Op::Add,
                    &value,
                    &op(world, Op::Mul, &digit, &base).await?,
                )
                .await?;
                base = change(world, Op::Mul, &base, &Val::Int(60)).await?;
            }
            return op(world, Op::Mul, &sign, &value).await;
        } else {
            return op(
                world,
                Op::Mul,
                &sign,
                &call(world, "builtins:int", Args::new([value_s.clone()])).await?,
            )
            .await;
        }
    })
}

/// `ruamel.yaml.constructor:SafeConstructor.construct_yaml_float`
fn safe_constructor_construct_yaml_float(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let value_so = world
            .call(&this, "construct_scalar", Args::new([node.clone()]))
            .await?;
        let mut value_s = world
            .call(
                &world
                    .call(&value_so, "replace", Args::new([text("_"), text("")]))
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        let mut sign = Val::Int(1);
        if equal(
            world,
            &item(world, &value_s, &Val::Int(0)).await?,
            &text("-"),
        )
        .await?
        {
            sign = Val::Int(-1);
        }
        if contains(
            world,
            &text("+-"),
            &item(world, &value_s, &Val::Int(0)).await?,
        )
        .await?
        {
            value_s = item(
                world,
                &value_s,
                &slice(world, Val::Int(1), Val::None, Val::None).await?,
            )
            .await?;
        }
        if equal(world, &value_s, &text(".inf")).await? {
            return op(world, Op::Mul, &sign, &world.get(&this, "inf_value").await?).await;
        } else if equal(world, &value_s, &text(".nan")).await? {
            return world.get(&this, "nan_value").await;
        } else if (!equal(
            world,
            &world.get(&this, "resolver.processing_version").await?,
            &Val::tuple([Val::Int(1), Val::Int(2)]),
        )
        .await?)
            && (contains(world, &value_s, &text(":")).await?)
        {
            let digits = list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(&value_s, "split", Args::new([text(":")]))
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let part = thing_3;
                    all_1.push(call(world, "builtins:float", Args::new([part.clone()])).await?);
                }
                all_1
            });
            world.call(&digits, "reverse", Args::default()).await?;
            let mut base = Val::Int(1);
            let mut value = Val::Float(0.0);
            let mut each_4 = Each::of(world, &digits).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let digit = thing_5;
                value = change(
                    world,
                    Op::Add,
                    &value,
                    &op(world, Op::Mul, &digit, &base).await?,
                )
                .await?;
                base = change(world, Op::Mul, &base, &Val::Int(60)).await?;
            }
            return op(world, Op::Mul, &sign, &value).await;
        } else {
            if (!equal(
                world,
                &world.get(&this, "resolver.processing_version").await?,
                &Val::tuple([Val::Int(1), Val::Int(2)]),
            )
            .await?)
                && (contains(world, &value_s, &text("e")).await?)
            {
                let [part_6, part_7] = unpack(
                    world,
                    &world
                        .call(&value_s, "split", Args::new([text("e")]))
                        .await?,
                )
                .await?;
                let mantissa = part_6;
                let _exponent = part_7;
                if !contains(world, &mantissa, &text(".")).await? {
                    call(
                        world,
                        "warnings:warn",
                        Args::new([call(
                            world,
                            "ruamel.yaml.constructor:MantissaNoDotYAML1_1Warning",
                            Args::new([node.clone(), value_so.clone()]),
                        )
                        .await?])
                        .with("stacklevel", Val::Int(1)),
                    )
                    .await?;
                }
            }
            return op(
                world,
                Op::Mul,
                &sign,
                &call(world, "builtins:float", Args::new([value_s.clone()])).await?,
            )
            .await;
        }
    })
}

/// `ruamel.yaml.constructor:SafeConstructor.construct_yaml_binary`
fn safe_constructor_construct_yaml_binary(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let base64 = world.look_up("base64").await?;
        let mut value = Val::None;
        let mut exc = Val::None;
        let mut done_1 = block(async {
            value = world
                .call(
                    &world
                        .call(&this, "construct_scalar", Args::new([node.clone()]))
                        .await?,
                    "encode",
                    Args::new([text("ascii")]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:UnicodeEncodeError")?).await? {
                exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "ruamel.yaml.constructor:ConstructorError",
                            Args::new([
                                Val::None,
                                Val::None,
                                {
                                    let mut shown_3 = String::new();
                                    shown_3.push_str("failed to convert base64 data into ascii: ");
                                    shown_3 += &shown(world, &exc, 's', "").await?;
                                    Val::from(shown_3)
                                },
                                world.get(&node, "start_mark").await?,
                            ]),
                        )
                        .await?,
                    )
                    .await);
                })
                .await;
            }
        }
        done_1?;
        let mut done_4 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&base64, "decodebytes", Args::new([value.clone()]))
                    .await?,
            ));
        })
        .await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.look_up("binascii:Error").await?).await? {
                exc = Val::from(error_5.clone());
                done_4 = block(async {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "ruamel.yaml.constructor:ConstructorError",
                            Args::new([
                                Val::None,
                                Val::None,
                                {
                                    let mut shown_6 = String::new();
                                    shown_6.push_str("failed to decode base64 data: ");
                                    shown_6 += &shown(world, &exc, 's', "").await?;
                                    Val::from(shown_6)
                                },
                                world.get(&node, "start_mark").await?,
                            ]),
                        )
                        .await?,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_4? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.constructor:SafeConstructor.construct_yaml_timestamp`
fn safe_constructor_construct_yaml_timestamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let mut values = locals.take("values");
        if values.is_none() {
            let mut match_ = Val::None;
            let mut done_1 = block(async {
                match_ = world
                    .call(
                        &world.get(&this, "timestamp_regexp").await?,
                        "match",
                        Args::new([world.get(&node, "value").await?]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:TypeError")?).await? {
                    done_1 = block(async {
                        match_ = Val::None;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_1?;
            if match_.is_none() {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "ruamel.yaml.constructor:ConstructorError",
                        Args::new([
                            Val::None,
                            Val::None,
                            {
                                let mut shown_3 = String::new();
                                shown_3.push_str("failed to construct timestamp from \"");
                                shown_3 +=
                                    &shown(world, &world.get(&node, "value").await?, ' ', "")
                                        .await?;
                                shown_3.push_str("\"");
                                Val::from(shown_3)
                            },
                            world.get(&node, "start_mark").await?,
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            values = world.call(&match_, "groupdict", Args::default()).await?;
        }
        call(
            world,
            "ruamel.yaml.constructor:create_timestamp",
            Args::default().all_named(&values, world).await?,
        )
        .await
    })
}

/// `ruamel.yaml.constructor:SafeConstructor.construct_yaml_omap`
fn safe_constructor_construct_yaml_omap(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let omap = call(
            world,
            "ruamel.yaml.constructor:ordereddict",
            Args::default(),
        )
        .await?;
        locals.give(omap.clone()).await?;
        if !(world
            .is_instance(
                &node,
                &world
                    .look_up("ruamel.yaml.constructor:SequenceNode")
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.constructor:ConstructorError",
                    Args::new([
                        text("while constructing an ordered map"),
                        world.get(&node, "start_mark").await?,
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("expected a sequence, but found ");
                            shown_1 +=
                                &shown(world, &world.get(&node, "id").await?, 's', "").await?;
                            Val::from(shown_1)
                        },
                        world.get(&node, "start_mark").await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        let mut each_2 = Each::of(world, &world.get(&node, "value").await?).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let subnode = thing_3;
            if !(world
                .is_instance(
                    &subnode,
                    &world.look_up("ruamel.yaml.constructor:MappingNode").await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "ruamel.yaml.constructor:ConstructorError",
                        Args::new([
                            text("while constructing an ordered map"),
                            world.get(&node, "start_mark").await?,
                            {
                                let mut shown_4 = String::new();
                                shown_4.push_str("expected a mapping of length 1, but found ");
                                shown_4 +=
                                    &shown(world, &world.get(&subnode, "id").await?, 's', "")
                                        .await?;
                                Val::from(shown_4)
                            },
                            world.get(&subnode, "start_mark").await?,
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            if !equal(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&subnode, "value").await?]),
                )
                .await?,
                &Val::Int(1),
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "ruamel.yaml.constructor:ConstructorError",
                        Args::new([
                            text("while constructing an ordered map"),
                            world.get(&node, "start_mark").await?,
                            {
                                let mut shown_5 = String::new();
                                shown_5.push_str("expected a single mapping item, but found ");
                                shown_5 += &shown(
                                    world,
                                    &call(
                                        world,
                                        "builtins:len",
                                        Args::new([world.get(&subnode, "value").await?]),
                                    )
                                    .await?,
                                    ' ',
                                    "d",
                                )
                                .await?;
                                shown_5.push_str(" items");
                                Val::from(shown_5)
                            },
                            world.get(&subnode, "start_mark").await?,
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            let [part_6, part_7] = unpack(
                world,
                &item(world, &world.get(&subnode, "value").await?, &Val::Int(0)).await?,
            )
            .await?;
            let key_node = part_6;
            let value_node = part_7;
            let key = world
                .call(&this, "construct_object", Args::new([key_node.clone()]))
                .await?;
            if !(!contains(world, &omap, &key).await?) {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
            let value = world
                .call(&this, "construct_object", Args::new([value_node.clone()]))
                .await?;
            put_item(world, &omap, &key, value.clone()).await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.constructor:SafeConstructor.construct_yaml_pairs`
fn safe_constructor_construct_yaml_pairs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let pairs = list(vec![]);
        locals.give(pairs.clone()).await?;
        if !(world
            .is_instance(
                &node,
                &world
                    .look_up("ruamel.yaml.constructor:SequenceNode")
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.constructor:ConstructorError",
                    Args::new([
                        text("while constructing pairs"),
                        world.get(&node, "start_mark").await?,
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("expected a sequence, but found ");
                            shown_1 +=
                                &shown(world, &world.get(&node, "id").await?, 's', "").await?;
                            Val::from(shown_1)
                        },
                        world.get(&node, "start_mark").await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        let mut each_2 = Each::of(world, &world.get(&node, "value").await?).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let subnode = thing_3;
            if !(world
                .is_instance(
                    &subnode,
                    &world.look_up("ruamel.yaml.constructor:MappingNode").await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "ruamel.yaml.constructor:ConstructorError",
                        Args::new([
                            text("while constructing pairs"),
                            world.get(&node, "start_mark").await?,
                            {
                                let mut shown_4 = String::new();
                                shown_4.push_str("expected a mapping of length 1, but found ");
                                shown_4 +=
                                    &shown(world, &world.get(&subnode, "id").await?, 's', "")
                                        .await?;
                                Val::from(shown_4)
                            },
                            world.get(&subnode, "start_mark").await?,
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            if !equal(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&subnode, "value").await?]),
                )
                .await?,
                &Val::Int(1),
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "ruamel.yaml.constructor:ConstructorError",
                        Args::new([
                            text("while constructing pairs"),
                            world.get(&node, "start_mark").await?,
                            {
                                let mut shown_5 = String::new();
                                shown_5.push_str("expected a single mapping item, but found ");
                                shown_5 += &shown(
                                    world,
                                    &call(
                                        world,
                                        "builtins:len",
                                        Args::new([world.get(&subnode, "value").await?]),
                                    )
                                    .await?,
                                    ' ',
                                    "d",
                                )
                                .await?;
                                shown_5.push_str(" items");
                                Val::from(shown_5)
                            },
                            world.get(&subnode, "start_mark").await?,
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            let [part_6, part_7] = unpack(
                world,
                &item(world, &world.get(&subnode, "value").await?, &Val::Int(0)).await?,
            )
            .await?;
            let key_node = part_6;
            let value_node = part_7;
            let key = world
                .call(&this, "construct_object", Args::new([key_node.clone()]))
                .await?;
            let value = world
                .call(&this, "construct_object", Args::new([value_node.clone()]))
                .await?;
            world
                .call(
                    &pairs,
                    "append",
                    Args::new([Val::tuple([key.clone(), value.clone()])]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.constructor:SafeConstructor.construct_yaml_set`
fn safe_constructor_construct_yaml_set(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let data = call(world, "builtins:set", Args::default()).await?;
        locals.give(data.clone()).await?;
        let value = world
            .call(&this, "construct_mapping", Args::new([node.clone()]))
            .await?;
        world
            .call(&data, "update", Args::new([value.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.constructor:SafeConstructor.construct_yaml_str`
fn safe_constructor_construct_yaml_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let value = world
            .call(&this, "construct_scalar", Args::new([node.clone()]))
            .await?;
        Ok(value.clone())
    })
}

/// `ruamel.yaml.constructor:SafeConstructor.construct_yaml_seq`
fn safe_constructor_construct_yaml_seq(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let data = world
            .call(&this, "yaml_base_list_type", Args::default())
            .await?;
        locals.give(data.clone()).await?;
        world
            .call(
                &data,
                "extend",
                Args::new([world
                    .call(&this, "construct_sequence", Args::new([node.clone()]))
                    .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.constructor:SafeConstructor.construct_yaml_map`
fn safe_constructor_construct_yaml_map(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let data = world
            .call(&this, "yaml_base_dict_type", Args::default())
            .await?;
        locals.give(data.clone()).await?;
        let value = world
            .call(&this, "construct_mapping", Args::new([node.clone()]))
            .await?;
        world
            .call(&data, "update", Args::new([value.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.constructor:SafeConstructor.construct_yaml_object`
fn safe_constructor_construct_yaml_object(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let cls = locals.take("cls");
        let data = world
            .call(&cls, "__new__", Args::new([cls.clone()]))
            .await?;
        locals.give(data.clone()).await?;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([data.clone(), text("__setstate__")]),
                )
                .await?,
            )
            .await?
        {
            let state = world
                .call(
                    &this,
                    "construct_mapping",
                    Args::new([node.clone()]).with("deep", Val::Bool(true)),
                )
                .await?;
            world
                .call(&data, "__setstate__", Args::new([state.clone()]))
                .await?;
        } else {
            let state = world
                .call(&this, "construct_mapping", Args::new([node.clone()]))
                .await?;
            world
                .call(
                    &world.get(&data, "__dict__").await?,
                    "update",
                    Args::new([state.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.constructor:SafeConstructor.construct_undefined`
fn safe_constructor_construct_undefined(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let node = locals.take("node");
        return Err(raised(
            world,
            &call(
                world,
                "ruamel.yaml.constructor:ConstructorError",
                Args::new([
                    Val::None,
                    Val::None,
                    {
                        let mut shown_1 = String::new();
                        shown_1.push_str("could not determine a constructor for the tag ");
                        shown_1 += &shown(world, &world.get(&node, "tag").await?, 'r', "").await?;
                        Val::from(shown_1)
                    },
                    world.get(&node, "start_mark").await?,
                ]),
            )
            .await?,
        )
        .await);
    })
}

/// `ruamel.yaml.constructor:Constructor.construct_python_str`
fn constructor_construct_python_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        world
            .call(&this, "construct_scalar", Args::new([node.clone()]))
            .await
    })
}

/// `ruamel.yaml.constructor:Constructor.construct_python_unicode`
fn constructor_construct_python_unicode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        world
            .call(&this, "construct_scalar", Args::new([node.clone()]))
            .await
    })
}

/// `ruamel.yaml.constructor:Constructor.construct_python_bytes`
fn constructor_construct_python_bytes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let base64 = world.look_up("base64").await?;
        let mut value = Val::None;
        let mut exc = Val::None;
        let mut done_1 = block(async {
            value = world
                .call(
                    &world
                        .call(&this, "construct_scalar", Args::new([node.clone()]))
                        .await?,
                    "encode",
                    Args::new([text("ascii")]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:UnicodeEncodeError")?).await? {
                exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "ruamel.yaml.constructor:ConstructorError",
                            Args::new([
                                Val::None,
                                Val::None,
                                {
                                    let mut shown_3 = String::new();
                                    shown_3.push_str("failed to convert base64 data into ascii: ");
                                    shown_3 += &shown(world, &exc, 's', "").await?;
                                    Val::from(shown_3)
                                },
                                world.get(&node, "start_mark").await?,
                            ]),
                        )
                        .await?,
                    )
                    .await);
                })
                .await;
            }
        }
        done_1?;
        let mut done_4 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&base64, "decodebytes", Args::new([value.clone()]))
                    .await?,
            ));
        })
        .await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.look_up("binascii:Error").await?).await? {
                exc = Val::from(error_5.clone());
                done_4 = block(async {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "ruamel.yaml.constructor:ConstructorError",
                            Args::new([
                                Val::None,
                                Val::None,
                                {
                                    let mut shown_6 = String::new();
                                    shown_6.push_str("failed to decode base64 data: ");
                                    shown_6 += &shown(world, &exc, 's', "").await?;
                                    Val::from(shown_6)
                                },
                                world.get(&node, "start_mark").await?,
                            ]),
                        )
                        .await?,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_4? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.constructor:Constructor.construct_python_long`
fn constructor_construct_python_long(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let val = world
            .call(&this, "construct_yaml_int", Args::new([node.clone()]))
            .await?;
        Ok(val.clone())
    })
}

/// `ruamel.yaml.constructor:Constructor.construct_python_complex`
fn constructor_construct_python_complex(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        call(
            world,
            "builtins:complex",
            Args::new([world
                .call(&this, "construct_scalar", Args::new([node.clone()]))
                .await?]),
        )
        .await
    })
}

/// `ruamel.yaml.constructor:Constructor.construct_python_tuple`
fn constructor_construct_python_tuple(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        call(
            world,
            "builtins:tuple",
            Args::new([world
                .call(&this, "construct_sequence", Args::new([node.clone()]))
                .await?]),
        )
        .await
    })
}

/// `ruamel.yaml.constructor:Constructor.find_python_module`
fn constructor_find_python_module(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let mark = locals.take("mark");
        if !world.is_true(&name).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.constructor:ConstructorError",
                    Args::new([
                        text("while constructing a Python module"),
                        mark.clone(),
                        text("expected non-empty name appended to the tag"),
                        mark.clone(),
                    ]),
                )
                .await?,
            )
            .await);
        }
        let mut done_1 = block(async {
            call(world, "builtins:__import__", Args::new([name.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ImportError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "ruamel.yaml.constructor:ConstructorError",
                            Args::new([
                                text("while constructing a Python module"),
                                mark.clone(),
                                {
                                    let mut shown_3 = String::new();
                                    shown_3.push_str("cannot find module ");
                                    shown_3 += &shown(world, &name, 'r', "").await?;
                                    shown_3.push_str(" (");
                                    shown_3 += &shown(world, &exc, 's', "").await?;
                                    shown_3.push_str(")");
                                    Val::from(shown_3)
                                },
                                mark.clone(),
                            ]),
                        )
                        .await?,
                    )
                    .await);
                })
                .await;
            }
        }
        done_1?;
        item(world, &world.look_up("sys:modules").await?, &name).await
    })
}

/// `ruamel.yaml.constructor:Constructor.find_python_name`
fn constructor_find_python_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let mark = locals.take("mark");
        if !world.is_true(&name).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.constructor:ConstructorError",
                    Args::new([
                        text("while constructing a Python object"),
                        mark.clone(),
                        text("expected non-empty name appended to the tag"),
                        mark.clone(),
                    ]),
                )
                .await?,
            )
            .await);
        }
        let mut lobject_name = Val::None;
        let mut module_name = Val::None;
        if contains(world, &name, &text(".")).await? {
            let lname = world.call(&name, "split", Args::new([text(".")])).await?;
            let lmodule_name = lname.clone();
            lobject_name = list(vec![]);
            while ordered(
                world,
                &call(world, "builtins:len", Args::new([lmodule_name.clone()])).await?,
                &Val::Int(1),
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                world
                    .call(
                        &lobject_name,
                        "insert",
                        Args::new([
                            Val::Int(0),
                            world.call(&lmodule_name, "pop", Args::default()).await?,
                        ]),
                    )
                    .await?;
                module_name = world
                    .call(&text("."), "join", Args::new([lmodule_name.clone()]))
                    .await?;
                let mut done_1 = block(async {
                    call(
                        world,
                        "builtins:__import__",
                        Args::new([module_name.clone()]),
                    )
                    .await?;
                    return Ok(Flow::Break);
                })
                .await;
                if let Err(error_2) = &done_1 {
                    let error_2 = error_2.clone();
                    if takes(world, &error_2, &world.name("builtins:ImportError")?).await? {
                        done_1 = block(async {
                            return Ok(Flow::Continue);
                        })
                        .await;
                    }
                }
                match done_1? {
                    Flow::Break => break,
                    Flow::Continue => continue,
                    Flow::Next | Flow::Return(_) => {}
                }
            }
        } else {
            module_name = world
                .look_up("ruamel.yaml.constructor:builtins_module")
                .await?;
            lobject_name = list(vec![name.clone()]);
        }
        let mut done_3 = block(async {
            call(
                world,
                "builtins:__import__",
                Args::new([module_name.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:ImportError")?).await? {
                let exc = Val::from(error_4.clone());
                done_3 = block(async {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "ruamel.yaml.constructor:ConstructorError",
                            Args::new([
                                text("while constructing a Python object"),
                                mark.clone(),
                                {
                                    let mut shown_5 = String::new();
                                    shown_5.push_str("cannot find module ");
                                    shown_5 += &shown(world, &module_name, 'r', "").await?;
                                    shown_5.push_str(" (");
                                    shown_5 += &shown(world, &exc, 's', "").await?;
                                    shown_5.push_str(")");
                                    Val::from(shown_5)
                                },
                                mark.clone(),
                            ]),
                        )
                        .await?,
                    )
                    .await);
                })
                .await;
            }
        }
        done_3?;
        let module = item(world, &world.look_up("sys:modules").await?, &module_name).await?;
        let object_name = world
            .call(&text("."), "join", Args::new([lobject_name.clone()]))
            .await?;
        let mut obj = module.clone();
        while world.is_true(&lobject_name).await? {
            if !(world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([obj.clone(), item(world, &lobject_name, &Val::Int(0)).await?]),
                    )
                    .await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "ruamel.yaml.constructor:ConstructorError",
                        Args::new([
                            text("while constructing a Python object"),
                            mark.clone(),
                            {
                                let mut shown_6 = String::new();
                                shown_6.push_str("cannot find ");
                                shown_6 += &shown(world, &object_name, 'r', "").await?;
                                shown_6.push_str(" in the module ");
                                shown_6 +=
                                    &shown(world, &world.get(&module, "__name__").await?, 'r', "")
                                        .await?;
                                Val::from(shown_6)
                            },
                            mark.clone(),
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            obj = call(
                world,
                "builtins:getattr",
                Args::new([
                    obj.clone(),
                    world
                        .call(&lobject_name, "pop", Args::new([Val::Int(0)]))
                        .await?,
                ]),
            )
            .await?;
        }
        Ok(obj.clone())
    })
}

/// `ruamel.yaml.constructor:Constructor.construct_python_name`
fn constructor_construct_python_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let suffix = locals.take("suffix");
        let node = locals.take("node");
        let value = world
            .call(&this, "construct_scalar", Args::new([node.clone()]))
            .await?;
        if world.is_true(&value).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.constructor:ConstructorError",
                    Args::new([
                        text("while constructing a Python name"),
                        world.get(&node, "start_mark").await?,
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("expected the empty value, but found ");
                            shown_1 += &shown(world, &value, 'r', "").await?;
                            Val::from(shown_1)
                        },
                        world.get(&node, "start_mark").await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(
                &this,
                "find_python_name",
                Args::new([suffix.clone(), world.get(&node, "start_mark").await?]),
            )
            .await
    })
}

/// `ruamel.yaml.constructor:Constructor.construct_python_module`
fn constructor_construct_python_module(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let suffix = locals.take("suffix");
        let node = locals.take("node");
        let value = world
            .call(&this, "construct_scalar", Args::new([node.clone()]))
            .await?;
        if world.is_true(&value).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.constructor:ConstructorError",
                    Args::new([
                        text("while constructing a Python module"),
                        world.get(&node, "start_mark").await?,
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("expected the empty value, but found ");
                            shown_1 += &shown(world, &value, 'r', "").await?;
                            Val::from(shown_1)
                        },
                        world.get(&node, "start_mark").await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(
                &this,
                "find_python_module",
                Args::new([suffix.clone(), world.get(&node, "start_mark").await?]),
            )
            .await
    })
}

/// `ruamel.yaml.constructor:Constructor.make_python_instance`
fn constructor_make_python_instance(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let suffix = locals.take("suffix");
        let node = locals.take("node");
        let mut args_ = locals.take("args");
        let mut kwds = locals.take("kwds");
        let newobj = locals.take("newobj");
        if !world.is_true(&args_).await? {
            args_ = list(vec![]);
        }
        if !world.is_true(&kwds).await? {
            kwds = NewDict::default().done();
        }
        let cls = world
            .call(
                &this,
                "find_python_name",
                Args::new([suffix.clone(), world.get(&node, "start_mark").await?]),
            )
            .await?;
        if world.is_true(&newobj).await?
            && world
                .is_instance(&cls, &world.name("builtins:type")?)
                .await?
        {
            return world
                .call(
                    &cls,
                    "__new__",
                    Args::new([cls.clone()])
                        .all(&args_, world)
                        .await?
                        .all_named(&kwds, world)
                        .await?,
                )
                .await;
        } else {
            return world
                .call(
                    &cls,
                    "__call__",
                    Args::default()
                        .all(&args_, world)
                        .await?
                        .all_named(&kwds, world)
                        .await?,
                )
                .await;
        }
    })
}

/// `ruamel.yaml.constructor:Constructor.set_python_instance_state`
fn constructor_set_python_instance_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let instance = locals.take("instance");
        let mut state = locals.take("state");
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([instance.clone(), text("__setstate__")]),
                )
                .await?,
            )
            .await?
        {
            world
                .call(&instance, "__setstate__", Args::new([state.clone()]))
                .await?;
        } else {
            let mut slotstate = NewDict::default().done();
            if world
                .is_instance(&state, &world.name("builtins:tuple")?)
                .await?
                && (equal(
                    world,
                    &call(world, "builtins:len", Args::new([state.clone()])).await?,
                    &Val::Int(2),
                )
                .await?)
            {
                let [part_1, part_2] = unpack(world, &state).await?;
                state = part_1;
                slotstate = part_2;
            }
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([instance.clone(), text("__dict__")]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &world.get(&instance, "__dict__").await?,
                        "update",
                        Args::new([state.clone()]),
                    )
                    .await?;
            } else if world.is_true(&state).await? {
                world
                    .call(&slotstate, "update", Args::new([state.clone()]))
                    .await?;
            }
            let mut each_3 = Each::of(
                world,
                &world.call(&slotstate, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let key = part_5;
                let value = part_6;
                call(
                    world,
                    "builtins:setattr",
                    Args::new([instance.clone(), key.clone(), value.clone()]),
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.constructor:Constructor.construct_python_object`
fn constructor_construct_python_object(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let suffix = locals.take("suffix");
        let node = locals.take("node");
        let instance = world
            .call(
                &this,
                "make_python_instance",
                Args::new([suffix.clone(), node.clone()]).with("newobj", Val::Bool(true)),
            )
            .await?;
        let new_1 = instance.clone();
        put_item(
            world,
            &world.get(&this, "recursive_objects").await?,
            &node,
            new_1,
        )
        .await?;
        locals.give(instance.clone()).await?;
        let deep = call(
            world,
            "builtins:hasattr",
            Args::new([instance.clone(), text("__setstate__")]),
        )
        .await?;
        let state = world
            .call(
                &this,
                "construct_mapping",
                Args::new([node.clone()]).with("deep", deep.clone()),
            )
            .await?;
        world
            .call(
                &this,
                "set_python_instance_state",
                Args::new([instance.clone(), state.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.constructor:Constructor.construct_python_object_apply`
fn constructor_construct_python_object_apply(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let suffix = locals.take("suffix");
        let node = locals.take("node");
        let newobj = locals.take("newobj");
        let mut args_ = Val::None;
        let mut kwds = Val::None;
        let mut state = Val::None;
        let mut listitems = Val::None;
        let mut dictitems = Val::None;
        if world
            .is_instance(
                &node,
                &world
                    .look_up("ruamel.yaml.constructor:SequenceNode")
                    .await?,
            )
            .await?
        {
            args_ = world
                .call(
                    &this,
                    "construct_sequence",
                    Args::new([node.clone()]).with("deep", Val::Bool(true)),
                )
                .await?;
            kwds = NewDict::default().done();
            state = NewDict::default().done();
            listitems = list(vec![]);
            dictitems = NewDict::default().done();
        } else {
            let value = world
                .call(
                    &this,
                    "construct_mapping",
                    Args::new([node.clone()]).with("deep", Val::Bool(true)),
                )
                .await?;
            args_ = world
                .call(&value, "get", Args::new([text("args"), list(vec![])]))
                .await?;
            kwds = world
                .call(
                    &value,
                    "get",
                    Args::new([text("kwds"), NewDict::default().done()]),
                )
                .await?;
            state = world
                .call(
                    &value,
                    "get",
                    Args::new([text("state"), NewDict::default().done()]),
                )
                .await?;
            listitems = world
                .call(&value, "get", Args::new([text("listitems"), list(vec![])]))
                .await?;
            dictitems = world
                .call(
                    &value,
                    "get",
                    Args::new([text("dictitems"), NewDict::default().done()]),
                )
                .await?;
        }
        let instance = world
            .call(
                &this,
                "make_python_instance",
                Args::new([
                    suffix.clone(),
                    node.clone(),
                    args_.clone(),
                    kwds.clone(),
                    newobj.clone(),
                ]),
            )
            .await?;
        if world
            .is_true(&call(world, "builtins:bool", Args::new([state.clone()])).await?)
            .await?
        {
            world
                .call(
                    &this,
                    "set_python_instance_state",
                    Args::new([instance.clone(), state.clone()]),
                )
                .await?;
        }
        if world
            .is_true(&call(world, "builtins:bool", Args::new([listitems.clone()])).await?)
            .await?
        {
            world
                .call(&instance, "extend", Args::new([listitems.clone()]))
                .await?;
        }
        if world
            .is_true(&call(world, "builtins:bool", Args::new([dictitems.clone()])).await?)
            .await?
        {
            let mut each_1 = Each::of(world, &dictitems).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let key = thing_2;
                put_item(world, &instance, &key, item(world, &dictitems, &key).await?).await?;
            }
        }
        Ok(instance.clone())
    })
}

/// `ruamel.yaml.constructor:Constructor.construct_python_object_new`
fn constructor_construct_python_object_new(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let suffix = locals.take("suffix");
        let node = locals.take("node");
        world
            .call(
                &this,
                "construct_python_object_apply",
                Args::new([suffix.clone(), node.clone()]).with("newobj", Val::Bool(true)),
            )
            .await
    })
}

/// `ruamel.yaml.constructor:Constructor.add_default_constructor`
fn constructor_add_default_constructor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let mut tag = locals.take("tag");
        let mut method = locals.take("method");
        let tag_base = locals.take("tag_base");
        if !(world
            .is_true(
                &world
                    .call(&tag, "startswith", Args::new([text("tag:")]))
                    .await?,
            )
            .await?)
        {
            if method.is_none() {
                method = op(world, Op::Add, &text("construct_yaml_"), &tag).await?;
            }
            tag = op(world, Op::Add, &tag_base, &tag).await?;
        }
        world
            .call(
                &cls,
                "add_constructor",
                Args::new([
                    tag.clone(),
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([cls.clone(), method.clone()]),
                    )
                    .await?,
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.constructor:RoundTripConstructor.comment`
fn round_trip_constructor_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let idx = locals.take("idx");
        if !(!world.get(&this, "loader.comment_handling").await?.is_none()) {
            return Err(raised(
                world,
                &call(world, "builtins:AssertionError", Args::default()).await?,
            )
            .await);
        }
        let x = item(world, &world.get(&this, "scanner.comments").await?, &idx).await?;
        world.call(&x, "set_assigned", Args::default()).await?;
        Ok(x.clone())
    })
}

/// `ruamel.yaml.constructor:RoundTripConstructor.comments`
fn round_trip_constructor_comments(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut list_of_comments = locals.take("list_of_comments");
        let idx = locals.take("idx");
        if list_of_comments.is_none() {
            return Ok(list(vec![]));
        }
        if !idx.is_none() {
            if item(world, &list_of_comments, &idx).await?.is_none() {
                return Ok(list(vec![]));
            }
            list_of_comments = item(world, &list_of_comments, &idx).await?;
        }
        let mut each_1 = Each::of(world, &list_of_comments).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let x = thing_2;
            locals
                .give(world.call(&this, "comment", Args::new([x.clone()])).await?)
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.constructor:RoundTripConstructor.construct_scalar`
fn round_trip_constructor_construct_scalar(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        if !(world
            .is_instance(
                &node,
                &world.look_up("ruamel.yaml.constructor:ScalarNode").await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.constructor:ConstructorError",
                    Args::new([
                        Val::None,
                        Val::None,
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("expected a scalar node, but found ");
                            shown_1 +=
                                &shown(world, &world.get(&node, "id").await?, 's', "").await?;
                            Val::from(shown_1)
                        },
                        world.get(&node, "start_mark").await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        if (equal(world, &world.get(&node, "style").await?, &text("|")).await?)
            && world
                .is_instance(
                    &world.get(&node, "value").await?,
                    &world.name("builtins:str")?,
                )
                .await?
        {
            let lss = call(
                world,
                "ruamel.yaml.constructor:LiteralScalarString",
                Args::new([world.get(&node, "value").await?])
                    .with("anchor", world.get(&node, "anchor").await?),
            )
            .await?;
            if world.is_true(&world.get(&this, "loader").await?).await?
                && (world.get(&this, "loader.comment_handling").await?.is_none())
            {
                if world.is_true(&world.get(&node, "comment").await?).await?
                    && world
                        .is_true(
                            &item(world, &world.get(&node, "comment").await?, &Val::Int(1)).await?,
                        )
                        .await?
                {
                    world
                        .set(
                            &lss,
                            "comment",
                            item(
                                world,
                                &item(world, &world.get(&node, "comment").await?, &Val::Int(1))
                                    .await?,
                                &Val::Int(0),
                            )
                            .await?,
                        )
                        .await?;
                }
            } else if (!world.get(&node, "comment").await?.is_none())
                && world
                    .is_true(&item(world, &world.get(&node, "comment").await?, &Val::Int(1)).await?)
                    .await?
            {
                world
                    .set(
                        &lss,
                        "comment",
                        world
                            .call(
                                &this,
                                "comment",
                                Args::new([item(
                                    world,
                                    &item(world, &world.get(&node, "comment").await?, &Val::Int(1))
                                        .await?,
                                    &Val::Int(0),
                                )
                                .await?]),
                            )
                            .await?,
                    )
                    .await?;
            }
            return Ok(lss.clone());
        }
        if (equal(world, &world.get(&node, "style").await?, &text(">")).await?)
            && world
                .is_instance(
                    &world.get(&node, "value").await?,
                    &world.name("builtins:str")?,
                )
                .await?
        {
            let fold_positions = list(vec![]);
            let mut idx = Val::Int(-1);
            loop {
                idx = world
                    .call(
                        &world.get(&node, "value").await?,
                        "find",
                        Args::new([text("\u{7}"), op(world, Op::Add, &idx, &Val::Int(1)).await?]),
                    )
                    .await?;
                if ordered(world, &idx, &Val::Int(0), std::cmp::Ordering::is_lt).await? {
                    break;
                }
                world
                    .call(
                        &fold_positions,
                        "append",
                        Args::new([op(
                            world,
                            Op::Sub,
                            &idx,
                            &call(world, "builtins:len", Args::new([fold_positions.clone()]))
                                .await?,
                        )
                        .await?]),
                    )
                    .await?;
            }
            let fss = call(
                world,
                "ruamel.yaml.constructor:FoldedScalarString",
                Args::new([world
                    .call(
                        &world.get(&node, "value").await?,
                        "replace",
                        Args::new([text("\u{7}"), text("")]),
                    )
                    .await?])
                .with("anchor", world.get(&node, "anchor").await?),
            )
            .await?;
            if world.is_true(&world.get(&this, "loader").await?).await?
                && (world.get(&this, "loader.comment_handling").await?.is_none())
            {
                if world.is_true(&world.get(&node, "comment").await?).await?
                    && world
                        .is_true(
                            &item(world, &world.get(&node, "comment").await?, &Val::Int(1)).await?,
                        )
                        .await?
                {
                    world
                        .set(
                            &fss,
                            "comment",
                            item(
                                world,
                                &item(world, &world.get(&node, "comment").await?, &Val::Int(1))
                                    .await?,
                                &Val::Int(0),
                            )
                            .await?,
                        )
                        .await?;
                }
            } else if (!world.get(&node, "comment").await?.is_none())
                && world
                    .is_true(&item(world, &world.get(&node, "comment").await?, &Val::Int(1)).await?)
                    .await?
            {
                world
                    .set(
                        &fss,
                        "comment",
                        world
                            .call(
                                &this,
                                "comment",
                                Args::new([item(
                                    world,
                                    &item(world, &world.get(&node, "comment").await?, &Val::Int(1))
                                        .await?,
                                    &Val::Int(0),
                                )
                                .await?]),
                            )
                            .await?,
                    )
                    .await?;
            }
            if world.is_true(&fold_positions).await? {
                world.set(&fss, "fold_pos", fold_positions.clone()).await?;
            }
            return Ok(fss.clone());
        } else if world
            .is_true(
                &call(
                    world,
                    "builtins:bool",
                    Args::new([world.get(&this, "_preserve_quotes").await?]),
                )
                .await?,
            )
            .await?
            && world
                .is_instance(
                    &world.get(&node, "value").await?,
                    &world.name("builtins:str")?,
                )
                .await?
        {
            if equal(world, &world.get(&node, "style").await?, &text("'")).await? {
                return call(
                    world,
                    "ruamel.yaml.constructor:SingleQuotedScalarString",
                    Args::new([world.get(&node, "value").await?])
                        .with("anchor", world.get(&node, "anchor").await?),
                )
                .await;
            }
            if equal(world, &world.get(&node, "style").await?, &text("\"")).await? {
                return call(
                    world,
                    "ruamel.yaml.constructor:DoubleQuotedScalarString",
                    Args::new([world.get(&node, "value").await?])
                        .with("anchor", world.get(&node, "anchor").await?),
                )
                .await;
            }
        }
        if world.is_true(&world.get(&node, "anchor").await?).await? {
            return call(
                world,
                "ruamel.yaml.constructor:PlainScalarString",
                Args::new([world.get(&node, "value").await?])
                    .with("anchor", world.get(&node, "anchor").await?),
            )
            .await;
        }
        world.get(&node, "value").await
    })
}

/// `ruamel.yaml.constructor:RoundTripConstructor.construct_yaml_int`
fn round_trip_constructor_construct_yaml_int(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let mut width = Val::None;
        let value_su = world
            .call(&this, "construct_scalar", Args::new([node.clone()]))
            .await?;
        let mut underscore = Val::None;
        let mut done_1 = block(async {
            let sx = world
                .call(&value_su, "rstrip", Args::new([text("_")]))
                .await?;
            underscore = list(vec![
                op(
                    world,
                    Op::Sub,
                    &op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:len", Args::new([sx.clone()])).await?,
                        &world.call(&sx, "rindex", Args::new([text("_")])).await?,
                    )
                    .await?,
                    &Val::Int(1),
                )
                .await?,
                Val::Bool(false),
                Val::Bool(false),
            ]);
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    underscore = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            } else if takes(world, &error_2, &world.name("builtins:IndexError")?).await? {
                done_1 = block(async {
                    underscore = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        let mut value_s = world
            .call(&value_su, "replace", Args::new([text("_"), text("")]))
            .await?;
        let mut sign = Val::Int(1);
        if contains(
            world,
            &text("+-"),
            &item(world, &value_s, &Val::Int(0)).await?,
        )
        .await?
        {
            if equal(
                world,
                &item(world, &value_s, &Val::Int(0)).await?,
                &text("-"),
            )
            .await?
            {
                sign = Val::Int(-1);
            }
            value_s = item(
                world,
                &value_s,
                &slice(world, Val::Int(1), Val::None, Val::None).await?,
            )
            .await?;
        }
        if world
            .is_true(
                &world
                    .call(&value_s, "startswith", Args::new([text("0b")]))
                    .await?,
            )
            .await?
        {
            if (ordered(
                world,
                &world.get(&this, "resolver.processing_version").await?,
                &Val::tuple([Val::Int(1), Val::Int(1)]),
                std::cmp::Ordering::is_gt,
            )
            .await?)
                && (equal(
                    world,
                    &item(world, &value_s, &Val::Int(2)).await?,
                    &text("0"),
                )
                .await?)
            {
                width = call(
                    world,
                    "builtins:len",
                    Args::new([item(
                        world,
                        &value_s,
                        &slice(world, Val::Int(2), Val::None, Val::None).await?,
                    )
                    .await?]),
                )
                .await?;
            }
            if !underscore.is_none() {
                put_item(
                    world,
                    &underscore,
                    &Val::Int(1),
                    Val::Bool(
                        equal(
                            world,
                            &item(world, &value_su, &Val::Int(2)).await?,
                            &text("_"),
                        )
                        .await?,
                    ),
                )
                .await?;
                put_item(
                    world,
                    &underscore,
                    &Val::Int(2),
                    Val::Bool(
                        (ordered(
                            world,
                            &call(
                                world,
                                "builtins:len",
                                Args::new([item(
                                    world,
                                    &value_su,
                                    &slice(world, Val::Int(2), Val::None, Val::None).await?,
                                )
                                .await?]),
                            )
                            .await?,
                            &Val::Int(1),
                            std::cmp::Ordering::is_gt,
                        )
                        .await?)
                            && (equal(
                                world,
                                &item(world, &value_su, &Val::Int(-1)).await?,
                                &text("_"),
                            )
                            .await?),
                    ),
                )
                .await?;
            }
            return call(
                world,
                "ruamel.yaml.constructor:BinaryInt",
                Args::new([op(
                    world,
                    Op::Mul,
                    &sign,
                    &call(
                        world,
                        "builtins:int",
                        Args::new([
                            item(
                                world,
                                &value_s,
                                &slice(world, Val::Int(2), Val::None, Val::None).await?,
                            )
                            .await?,
                            Val::Int(2),
                        ]),
                    )
                    .await?,
                )
                .await?])
                .with("width", width.clone())
                .with("underscore", underscore.clone())
                .with("anchor", world.get(&node, "anchor").await?),
            )
            .await;
        } else if world
            .is_true(
                &world
                    .call(&value_s, "startswith", Args::new([text("0x")]))
                    .await?,
            )
            .await?
        {
            if (ordered(
                world,
                &world.get(&this, "resolver.processing_version").await?,
                &Val::tuple([Val::Int(1), Val::Int(1)]),
                std::cmp::Ordering::is_gt,
            )
            .await?)
                && (equal(
                    world,
                    &item(world, &value_s, &Val::Int(2)).await?,
                    &text("0"),
                )
                .await?)
            {
                width = call(
                    world,
                    "builtins:len",
                    Args::new([item(
                        world,
                        &value_s,
                        &slice(world, Val::Int(2), Val::None, Val::None).await?,
                    )
                    .await?]),
                )
                .await?;
            }
            let mut hex_fun = world.look_up("ruamel.yaml.constructor:HexInt").await?;
            let mut each_3 = Each::of(
                world,
                &item(
                    world,
                    &value_s,
                    &slice(world, Val::Int(2), Val::None, Val::None).await?,
                )
                .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let ch = thing_4;
                if contains(world, &text("ABCDEF"), &ch).await? {
                    hex_fun = world.look_up("ruamel.yaml.constructor:HexCapsInt").await?;
                    break;
                }
                if contains(world, &text("abcdef"), &ch).await? {
                    break;
                }
            }
            if !underscore.is_none() {
                put_item(
                    world,
                    &underscore,
                    &Val::Int(1),
                    Val::Bool(
                        equal(
                            world,
                            &item(world, &value_su, &Val::Int(2)).await?,
                            &text("_"),
                        )
                        .await?,
                    ),
                )
                .await?;
                put_item(
                    world,
                    &underscore,
                    &Val::Int(2),
                    Val::Bool(
                        (ordered(
                            world,
                            &call(
                                world,
                                "builtins:len",
                                Args::new([item(
                                    world,
                                    &value_su,
                                    &slice(world, Val::Int(2), Val::None, Val::None).await?,
                                )
                                .await?]),
                            )
                            .await?,
                            &Val::Int(1),
                            std::cmp::Ordering::is_gt,
                        )
                        .await?)
                            && (equal(
                                world,
                                &item(world, &value_su, &Val::Int(-1)).await?,
                                &text("_"),
                            )
                            .await?),
                    ),
                )
                .await?;
            }
            return world
                .call(
                    &hex_fun,
                    "__call__",
                    Args::new([op(
                        world,
                        Op::Mul,
                        &sign,
                        &call(
                            world,
                            "builtins:int",
                            Args::new([
                                item(
                                    world,
                                    &value_s,
                                    &slice(world, Val::Int(2), Val::None, Val::None).await?,
                                )
                                .await?,
                                Val::Int(16),
                            ]),
                        )
                        .await?,
                    )
                    .await?])
                    .with("width", width.clone())
                    .with("underscore", underscore.clone())
                    .with("anchor", world.get(&node, "anchor").await?),
                )
                .await;
        } else if world
            .is_true(
                &world
                    .call(&value_s, "startswith", Args::new([text("0o")]))
                    .await?,
            )
            .await?
        {
            if (ordered(
                world,
                &world.get(&this, "resolver.processing_version").await?,
                &Val::tuple([Val::Int(1), Val::Int(1)]),
                std::cmp::Ordering::is_gt,
            )
            .await?)
                && (equal(
                    world,
                    &item(world, &value_s, &Val::Int(2)).await?,
                    &text("0"),
                )
                .await?)
            {
                width = call(
                    world,
                    "builtins:len",
                    Args::new([item(
                        world,
                        &value_s,
                        &slice(world, Val::Int(2), Val::None, Val::None).await?,
                    )
                    .await?]),
                )
                .await?;
            }
            if !underscore.is_none() {
                put_item(
                    world,
                    &underscore,
                    &Val::Int(1),
                    Val::Bool(
                        equal(
                            world,
                            &item(world, &value_su, &Val::Int(2)).await?,
                            &text("_"),
                        )
                        .await?,
                    ),
                )
                .await?;
                put_item(
                    world,
                    &underscore,
                    &Val::Int(2),
                    Val::Bool(
                        (ordered(
                            world,
                            &call(
                                world,
                                "builtins:len",
                                Args::new([item(
                                    world,
                                    &value_su,
                                    &slice(world, Val::Int(2), Val::None, Val::None).await?,
                                )
                                .await?]),
                            )
                            .await?,
                            &Val::Int(1),
                            std::cmp::Ordering::is_gt,
                        )
                        .await?)
                            && (equal(
                                world,
                                &item(world, &value_su, &Val::Int(-1)).await?,
                                &text("_"),
                            )
                            .await?),
                    ),
                )
                .await?;
            }
            return call(
                world,
                "ruamel.yaml.constructor:OctalInt",
                Args::new([op(
                    world,
                    Op::Mul,
                    &sign,
                    &call(
                        world,
                        "builtins:int",
                        Args::new([
                            item(
                                world,
                                &value_s,
                                &slice(world, Val::Int(2), Val::None, Val::None).await?,
                            )
                            .await?,
                            Val::Int(8),
                        ]),
                    )
                    .await?,
                )
                .await?])
                .with("width", width.clone())
                .with("underscore", underscore.clone())
                .with("anchor", world.get(&node, "anchor").await?),
            )
            .await;
        } else if (!equal(
            world,
            &world.get(&this, "resolver.processing_version").await?,
            &Val::tuple([Val::Int(1), Val::Int(2)]),
        )
        .await?)
            && (ordered(
                world,
                &call(world, "builtins:len", Args::new([value_s.clone()])).await?,
                &Val::Int(1),
                std::cmp::Ordering::is_gt,
            )
            .await?)
            && (equal(
                world,
                &item(world, &value_s, &Val::Int(0)).await?,
                &text("0"),
            )
            .await?)
        {
            return call(
                world,
                "ruamel.yaml.constructor:OctalInt",
                Args::new([op(
                    world,
                    Op::Mul,
                    &sign,
                    &call(
                        world,
                        "builtins:int",
                        Args::new([value_s.clone(), Val::Int(8)]),
                    )
                    .await?,
                )
                .await?])
                .with("width", width.clone())
                .with("underscore", underscore.clone())
                .with("anchor", world.get(&node, "anchor").await?),
            )
            .await;
        } else if (!equal(
            world,
            &world.get(&this, "resolver.processing_version").await?,
            &Val::tuple([Val::Int(1), Val::Int(2)]),
        )
        .await?)
            && (contains(world, &value_s, &text(":")).await?)
        {
            let digits = list({
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(
                    world,
                    &world
                        .call(&value_s, "split", Args::new([text(":")]))
                        .await?,
                )
                .await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let part = thing_7;
                    all_5.push(call(world, "builtins:int", Args::new([part.clone()])).await?);
                }
                all_5
            });
            world.call(&digits, "reverse", Args::default()).await?;
            let mut base = Val::Int(1);
            let mut value = Val::Int(0);
            let mut each_8 = Each::of(world, &digits).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let digit = thing_9;
                value = change(
                    world,
                    Op::Add,
                    &value,
                    &op(world, Op::Mul, &digit, &base).await?,
                )
                .await?;
                base = change(world, Op::Mul, &base, &Val::Int(60)).await?;
            }
            return op(world, Op::Mul, &sign, &value).await;
        } else if (ordered(
            world,
            &world.get(&this, "resolver.processing_version").await?,
            &Val::tuple([Val::Int(1), Val::Int(1)]),
            std::cmp::Ordering::is_gt,
        )
        .await?)
            && (equal(
                world,
                &item(world, &value_s, &Val::Int(0)).await?,
                &text("0"),
            )
            .await?)
        {
            if !underscore.is_none() {
                put_item(
                    world,
                    &underscore,
                    &Val::Int(2),
                    Val::Bool(
                        (ordered(
                            world,
                            &call(world, "builtins:len", Args::new([value_su.clone()])).await?,
                            &Val::Int(1),
                            std::cmp::Ordering::is_gt,
                        )
                        .await?)
                            && (equal(
                                world,
                                &item(world, &value_su, &Val::Int(-1)).await?,
                                &text("_"),
                            )
                            .await?),
                    ),
                )
                .await?;
            }
            return call(
                world,
                "ruamel.yaml.constructor:ScalarInt",
                Args::new([op(
                    world,
                    Op::Mul,
                    &sign,
                    &call(world, "builtins:int", Args::new([value_s.clone()])).await?,
                )
                .await?])
                .with(
                    "width",
                    call(world, "builtins:len", Args::new([value_s.clone()])).await?,
                )
                .with("underscore", underscore.clone())
                .with("anchor", world.get(&node, "anchor").await?),
            )
            .await;
        } else if world.is_true(&underscore).await? {
            put_item(
                world,
                &underscore,
                &Val::Int(2),
                Val::Bool(
                    (ordered(
                        world,
                        &call(world, "builtins:len", Args::new([value_su.clone()])).await?,
                        &Val::Int(1),
                        std::cmp::Ordering::is_gt,
                    )
                    .await?)
                        && (equal(
                            world,
                            &item(world, &value_su, &Val::Int(-1)).await?,
                            &text("_"),
                        )
                        .await?),
                ),
            )
            .await?;
            return call(
                world,
                "ruamel.yaml.constructor:ScalarInt",
                Args::new([op(
                    world,
                    Op::Mul,
                    &sign,
                    &call(world, "builtins:int", Args::new([value_s.clone()])).await?,
                )
                .await?])
                .with("width", Val::None)
                .with("underscore", underscore.clone())
                .with("anchor", world.get(&node, "anchor").await?),
            )
            .await;
        } else if world.is_true(&world.get(&node, "anchor").await?).await? {
            return call(
                world,
                "ruamel.yaml.constructor:ScalarInt",
                Args::new([op(
                    world,
                    Op::Mul,
                    &sign,
                    &call(world, "builtins:int", Args::new([value_s.clone()])).await?,
                )
                .await?])
                .with("width", Val::None)
                .with("anchor", world.get(&node, "anchor").await?),
            )
            .await;
        } else {
            return op(
                world,
                Op::Mul,
                &sign,
                &call(world, "builtins:int", Args::new([value_s.clone()])).await?,
            )
            .await;
        }
    })
}

/// `ruamel.yaml.constructor:RoundTripConstructor.construct_yaml_float`
fn round_trip_constructor_construct_yaml_float(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let leading_zeros = world.closure("ruamel.yaml.constructor:RoundTripConstructor.construct_yaml_float.<locals>.leading_zeros", &[], round_trip_constructor_construct_yaml_float_leading_zeros, vec![Param { name: "v", kind: "", default: None }], &[]);
        let mut m_sign = Val::Bool(false);
        let value_so = world
            .call(&this, "construct_scalar", Args::new([node.clone()]))
            .await?;
        let mut value_s = world
            .call(
                &world
                    .call(&value_so, "replace", Args::new([text("_"), text("")]))
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        let mut sign = Val::Int(1);
        if equal(
            world,
            &item(world, &value_s, &Val::Int(0)).await?,
            &text("-"),
        )
        .await?
        {
            sign = Val::Int(-1);
        }
        if contains(
            world,
            &text("+-"),
            &item(world, &value_s, &Val::Int(0)).await?,
        )
        .await?
        {
            m_sign = item(world, &value_s, &Val::Int(0)).await?;
            value_s = item(
                world,
                &value_s,
                &slice(world, Val::Int(1), Val::None, Val::None).await?,
            )
            .await?;
        }
        if equal(world, &value_s, &text(".inf")).await? {
            return op(world, Op::Mul, &sign, &world.get(&this, "inf_value").await?).await;
        }
        if equal(world, &value_s, &text(".nan")).await? {
            return world.get(&this, "nan_value").await;
        }
        if (!equal(
            world,
            &world.get(&this, "resolver.processing_version").await?,
            &Val::tuple([Val::Int(1), Val::Int(2)]),
        )
        .await?)
            && (contains(world, &value_s, &text(":")).await?)
        {
            let digits = list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(&value_s, "split", Args::new([text(":")]))
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let part = thing_3;
                    all_1.push(call(world, "builtins:float", Args::new([part.clone()])).await?);
                }
                all_1
            });
            world.call(&digits, "reverse", Args::default()).await?;
            let mut base = Val::Int(1);
            let mut value = Val::Float(0.0);
            let mut each_4 = Each::of(world, &digits).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let digit = thing_5;
                value = change(
                    world,
                    Op::Add,
                    &value,
                    &op(world, Op::Mul, &digit, &base).await?,
                )
                .await?;
                base = change(world, Op::Mul, &base, &Val::Int(60)).await?;
            }
            return op(world, Op::Mul, &sign, &value).await;
        }
        let mut lead0 = Val::None;
        let mut width = Val::None;
        let mut prec = Val::None;
        if contains(world, &value_s, &text("e")).await? {
            let mut mantissa = Val::None;
            let mut exponent = Val::None;
            let mut exp = Val::None;
            let mut done_6 = block(async {
                let [part_7, part_8] = unpack(
                    world,
                    &world
                        .call(&value_so, "split", Args::new([text("e")]))
                        .await?,
                )
                .await?;
                mantissa = part_7;
                exponent = part_8;
                exp = text("e");
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_9) = &done_6 {
                let error_9 = error_9.clone();
                if takes(world, &error_9, &world.name("builtins:ValueError")?).await? {
                    done_6 = block(async {
                        let [part_10, part_11] = unpack(
                            world,
                            &world
                                .call(&value_so, "split", Args::new([text("E")]))
                                .await?,
                        )
                        .await?;
                        mantissa = part_10;
                        exponent = part_11;
                        exp = text("E");
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_6?;
            if !equal(
                world,
                &world.get(&this, "resolver.processing_version").await?,
                &Val::tuple([Val::Int(1), Val::Int(2)]),
            )
            .await?
            {
                if !contains(world, &mantissa, &text(".")).await? {
                    call(
                        world,
                        "warnings:warn",
                        Args::new([call(
                            world,
                            "ruamel.yaml.constructor:MantissaNoDotYAML1_1Warning",
                            Args::new([node.clone(), value_so.clone()]),
                        )
                        .await?])
                        .with("stacklevel", Val::Int(1)),
                    )
                    .await?;
                }
            }
            lead0 = world
                .call(&leading_zeros, "__call__", Args::new([mantissa.clone()]))
                .await?;
            width = call(world, "builtins:len", Args::new([mantissa.clone()])).await?;
            prec = world
                .call(&mantissa, "find", Args::new([text(".")]))
                .await?;
            if world.is_true(&m_sign).await? {
                width = change(world, Op::Sub, &width, &Val::Int(1)).await?;
            }
            let e_width = call(world, "builtins:len", Args::new([exponent.clone()])).await?;
            let e_sign = Val::Bool(
                contains(
                    world,
                    &text("+-"),
                    &item(world, &exponent, &Val::Int(0)).await?,
                )
                .await?,
            );
            return call(
                world,
                "ruamel.yaml.constructor:ScalarFloat",
                Args::new([op(
                    world,
                    Op::Mul,
                    &sign,
                    &call(world, "builtins:float", Args::new([value_s.clone()])).await?,
                )
                .await?])
                .with("width", width.clone())
                .with("prec", prec.clone())
                .with("m_sign", m_sign.clone())
                .with("m_lead0", lead0.clone())
                .with("exp", exp.clone())
                .with("e_width", e_width.clone())
                .with("e_sign", e_sign.clone())
                .with("anchor", world.get(&node, "anchor").await?),
            )
            .await;
        }
        width = call(world, "builtins:len", Args::new([value_so.clone()])).await?;
        prec = world
            .call(&value_so, "find", Args::new([text(".")]))
            .await?;
        lead0 = world
            .call(&leading_zeros, "__call__", Args::new([value_so.clone()]))
            .await?;
        call(
            world,
            "ruamel.yaml.constructor:ScalarFloat",
            Args::new([op(
                world,
                Op::Mul,
                &sign,
                &call(world, "builtins:float", Args::new([value_s.clone()])).await?,
            )
            .await?])
            .with("width", width.clone())
            .with("prec", prec.clone())
            .with("m_sign", m_sign.clone())
            .with("m_lead0", lead0.clone())
            .with("anchor", world.get(&node, "anchor").await?),
        )
        .await
    })
}

/// `ruamel.yaml.constructor:RoundTripConstructor.construct_yaml_float.<locals>.leading_zeros`
fn round_trip_constructor_construct_yaml_float_leading_zeros(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let v = locals.take("v");
        let mut lead0 = Val::Int(0);
        let mut idx = Val::Int(0);
        while (ordered(
            world,
            &idx,
            &call(world, "builtins:len", Args::new([v.clone()])).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?)
            && (contains(world, &text("0."), &item(world, &v, &idx).await?).await?)
        {
            if equal(world, &item(world, &v, &idx).await?, &text("0")).await? {
                lead0 = change(world, Op::Add, &lead0, &Val::Int(1)).await?;
            }
            idx = change(world, Op::Add, &idx, &Val::Int(1)).await?;
        }
        Ok(lead0.clone())
    })
}

/// `ruamel.yaml.constructor:RoundTripConstructor.construct_yaml_str`
fn round_trip_constructor_construct_yaml_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let mut value = Val::None;
        if world
            .is_true(&world.get(&node, "ctag.handle").await?)
            .await?
        {
            value = world
                .call(&this, "construct_unknown", Args::new([node.clone()]))
                .await?;
        } else {
            value = world
                .call(&this, "construct_scalar", Args::new([node.clone()]))
                .await?;
        }
        if world
            .is_instance(
                &value,
                &world
                    .look_up("ruamel.yaml.constructor:ScalarString")
                    .await?,
            )
            .await?
        {
            return Ok(value.clone());
        }
        Ok(value.clone())
    })
}

/// `ruamel.yaml.constructor:RoundTripConstructor.construct_rt_sequence`
fn round_trip_constructor_construct_rt_sequence(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let seqtyp = locals.take("seqtyp");
        let deep = locals.take("deep");
        if !(world
            .is_instance(
                &node,
                &world
                    .look_up("ruamel.yaml.constructor:SequenceNode")
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.constructor:ConstructorError",
                    Args::new([
                        Val::None,
                        Val::None,
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("expected a sequence node, but found ");
                            shown_1 +=
                                &shown(world, &world.get(&node, "id").await?, 's', "").await?;
                            Val::from(shown_1)
                        },
                        world.get(&node, "start_mark").await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        let ret_val = list(vec![]);
        if world.is_true(&world.get(&this, "loader").await?).await?
            && (world.get(&this, "loader.comment_handling").await?.is_none())
        {
            if world.is_true(&world.get(&node, "comment").await?).await? {
                world
                    .call(
                        &seqtyp,
                        "_yaml_add_comment",
                        Args::new([item(
                            world,
                            &world.get(&node, "comment").await?,
                            &slice(world, Val::None, Val::Int(2), Val::None).await?,
                        )
                        .await?]),
                    )
                    .await?;
                if ordered(
                    world,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([world.get(&node, "comment").await?]),
                    )
                    .await?,
                    &Val::Int(2),
                    std::cmp::Ordering::is_gt,
                )
                .await?
                {
                    world
                        .call(
                            &seqtyp,
                            "yaml_end_comment_extend",
                            Args::new([item(
                                world,
                                &world.get(&node, "comment").await?,
                                &Val::Int(2),
                            )
                            .await?])
                            .with("clear", Val::Bool(true)),
                        )
                        .await?;
                }
            }
        } else if world.is_true(&world.get(&node, "comment").await?).await? {
            call(
                world,
                "ruamel.yaml.constructor:nprintf",
                Args::new([text("nc3"), world.get(&node, "comment").await?]),
            )
            .await?;
        }
        if world.is_true(&world.get(&node, "anchor").await?).await? {
            let templated_id = world.look_up("ruamel.yaml.serializer:templated_id").await?;
            if !(world
                .is_true(
                    &world
                        .call(
                            &templated_id,
                            "__call__",
                            Args::new([world.get(&node, "anchor").await?]),
                        )
                        .await?,
                )
                .await?)
            {
                world
                    .call(
                        &seqtyp,
                        "yaml_set_anchor",
                        Args::new([world.get(&node, "anchor").await?]),
                    )
                    .await?;
            }
        }
        let mut each_2 = Each::of(
            world,
            &call(
                world,
                "builtins:enumerate",
                Args::new([world.get(&node, "value").await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5] = unpack(world, &thing_3).await?;
            let idx = part_4;
            let child = part_5;
            if world.is_true(&world.get(&child, "comment").await?).await? {
                world
                    .call(
                        &seqtyp,
                        "_yaml_add_comment",
                        Args::new([world.get(&child, "comment").await?]).with("key", idx.clone()),
                    )
                    .await?;
                world.set(&child, "comment", Val::None).await?;
            }
            world
                .call(
                    &ret_val,
                    "append",
                    Args::new([world
                        .call(
                            &this,
                            "construct_object",
                            Args::new([child.clone()]).with("deep", deep.clone()),
                        )
                        .await?]),
                )
                .await?;
            world
                .call(
                    &seqtyp,
                    "_yaml_set_idx_line_col",
                    Args::new([
                        idx.clone(),
                        list(vec![
                            world.get(&child, "start_mark.line").await?,
                            world.get(&child, "start_mark.column").await?,
                        ]),
                    ]),
                )
                .await?;
        }
        Ok(ret_val.clone())
    })
}

/// `ruamel.yaml.constructor:RoundTripConstructor.flatten_mapping`
fn round_trip_constructor_flatten_mapping(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let node = locals.take("node");
        let mergevalue = world.look_up("ruamel.yaml.mergevalue:MergeValue").await?;
        let constructed = world.closure(
            "ruamel.yaml.constructor:RoundTripConstructor.flatten_mapping.<locals>.constructed",
            &[],
            round_trip_constructor_flatten_mapping_constructed,
            vec![Param {
                name: "value_node",
                kind: "",
                default: None,
            }],
            &[("self", &this)],
        );
        let merge_map_list = world.call(&mergevalue, "__call__", Args::default()).await?;
        let mut index = Val::Int(0);
        let mut args_ = Val::None;
        let mut subnode = Val::None;
        while ordered(
            world,
            &index,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&node, "value").await?]),
            )
            .await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let [part_1, part_2] = unpack(
                world,
                &item(world, &world.get(&node, "value").await?, &index).await?,
            )
            .await?;
            let key_node = part_1;
            let value_node = part_2;
            if equal(
                world,
                &world.get(&key_node, "tag").await?,
                &text("tag:yaml.org,2002:merge"),
            )
            .await?
            {
                if world
                    .is_true(
                        &call(world, "builtins:len", Args::new([merge_map_list.clone()])).await?,
                    )
                    .await?
                {
                    args_ = list(vec![
                        text("while constructing a mapping"),
                        world.get(&node, "start_mark").await?,
                        text("found duplicate merge key \"<<\""),
                        world.get(&key_node, "start_mark").await?,
                        text(
                            "                        Duplicate merge keys are never allowed, not even when\n                        `.allow_duplicate_keys` is set to True\n                        ",
                        ),
                    ]);
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "ruamel.yaml.constructor:DuplicateKeyError",
                            Args::default().all(&args_, world).await?,
                        )
                        .await?,
                    )
                    .await);
                }
                remove_item(world, &world.get(&node, "value").await?, &index).await?;
                world
                    .set(&merge_map_list, "merge_pos", index.clone())
                    .await?;
                if world
                    .is_instance(
                        &value_node,
                        &world.look_up("ruamel.yaml.constructor:MappingNode").await?,
                    )
                    .await?
                {
                    world
                        .call(
                            &merge_map_list,
                            "append",
                            Args::new([world
                                .call(&constructed, "__call__", Args::new([value_node.clone()]))
                                .await?]),
                        )
                        .await?;
                } else if world
                    .is_instance(
                        &value_node,
                        &world
                            .look_up("ruamel.yaml.constructor:SequenceNode")
                            .await?,
                    )
                    .await?
                {
                    world
                        .call(
                            &merge_map_list,
                            "set_sequence",
                            Args::new([world
                                .call(&constructed, "__call__", Args::new([value_node.clone()]))
                                .await?]),
                        )
                        .await?;
                    let mut each_3 =
                        Each::of(world, &world.get(&value_node, "value").await?).await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        subnode = thing_4;
                        if !(world
                            .is_instance(
                                &subnode,
                                &world.look_up("ruamel.yaml.constructor:MappingNode").await?,
                            )
                            .await?)
                        {
                            return Err(raised(
                                world,
                                &call(
                                    world,
                                    "ruamel.yaml.constructor:ConstructorError",
                                    Args::new([
                                        text("while constructing a mapping"),
                                        world.get(&node, "start_mark").await?,
                                        {
                                            let mut shown_5 = String::new();
                                            shown_5.push_str(
                                                "expected a mapping for merging, but found ",
                                            );
                                            shown_5 += &shown(
                                                world,
                                                &world.get(&subnode, "id").await?,
                                                's',
                                                "",
                                            )
                                            .await?;
                                            Val::from(shown_5)
                                        },
                                        world.get(&subnode, "start_mark").await?,
                                    ]),
                                )
                                .await?,
                            )
                            .await);
                        }
                        world
                            .call(
                                &merge_map_list,
                                "append",
                                Args::new([world
                                    .call(&constructed, "__call__", Args::new([subnode.clone()]))
                                    .await?]),
                            )
                            .await?;
                    }
                } else {
                    return Err(raised(world, &call(world, "ruamel.yaml.constructor:ConstructorError", Args::new([text("while constructing a mapping"), world.get(&node, "start_mark").await?, { let mut shown_6 = String::new();
shown_6.push_str("expected a mapping or list of mappings for merging, but found ");
shown_6 += &shown(world, &world.get(&value_node, "id").await?, 's', "").await?;
Val::from(shown_6) }, world.get(&value_node, "start_mark").await?])).await?).await);
                }
            } else if equal(
                world,
                &world.get(&key_node, "tag").await?,
                &text("tag:yaml.org,2002:value"),
            )
            .await?
            {
                world
                    .set(&key_node, "tag", text("tag:yaml.org,2002:str"))
                    .await?;
                index = change(world, Op::Add, &index, &Val::Int(1)).await?;
            } else {
                index = change(world, Op::Add, &index, &Val::Int(1)).await?;
            }
        }
        Ok(merge_map_list.clone())
    })
}

/// `ruamel.yaml.constructor:RoundTripConstructor.flatten_mapping.<locals>.constructed`
fn round_trip_constructor_flatten_mapping_constructed(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value_node = locals.take("value_node");
        let this = locals.shared("self");
        let mut value = Val::None;
        if contains(
            world,
            &world.get(&this.get(), "constructed_objects").await?,
            &value_node,
        )
        .await?
        {
            value = item(
                world,
                &world.get(&this.get(), "constructed_objects").await?,
                &value_node,
            )
            .await?;
        } else {
            value = world
                .call(
                    &this.get(),
                    "construct_object",
                    Args::new([value_node.clone()]).with("deep", Val::Bool(true)),
                )
                .await?;
        }
        Ok(value.clone())
    })
}

/// `ruamel.yaml.constructor:RoundTripConstructor._sentinel`
fn round_trip_constructor_sentinel(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `ruamel.yaml.constructor:RoundTripConstructor.construct_mapping`
fn round_trip_constructor_construct_mapping(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let maptyp = locals.take("maptyp");
        let deep = locals.take("deep");
        if !(world
            .is_instance(
                &node,
                &world.look_up("ruamel.yaml.constructor:MappingNode").await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.constructor:ConstructorError",
                    Args::new([
                        Val::None,
                        Val::None,
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("expected a mapping node, but found ");
                            shown_1 +=
                                &shown(world, &world.get(&node, "id").await?, 's', "").await?;
                            Val::from(shown_1)
                        },
                        world.get(&node, "start_mark").await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        let merge_map = world
            .call(&this, "flatten_mapping", Args::new([node.clone()]))
            .await?;
        if world.is_true(&world.get(&this, "loader").await?).await?
            && (world.get(&this, "loader.comment_handling").await?.is_none())
        {
            if world.is_true(&world.get(&node, "comment").await?).await? {
                world
                    .call(
                        &maptyp,
                        "_yaml_add_comment",
                        Args::new([item(
                            world,
                            &world.get(&node, "comment").await?,
                            &slice(world, Val::None, Val::Int(2), Val::None).await?,
                        )
                        .await?]),
                    )
                    .await?;
                if ordered(
                    world,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([world.get(&node, "comment").await?]),
                    )
                    .await?,
                    &Val::Int(2),
                    std::cmp::Ordering::is_gt,
                )
                .await?
                {
                    world
                        .call(
                            &maptyp,
                            "yaml_end_comment_extend",
                            Args::new([item(
                                world,
                                &world.get(&node, "comment").await?,
                                &Val::Int(2),
                            )
                            .await?])
                            .with("clear", Val::Bool(true)),
                        )
                        .await?;
                }
            }
        } else if world.is_true(&world.get(&node, "comment").await?).await? {
            if world.get(&maptyp, "ca.pre").await?.is_none() {
                let new_2 = list(vec![]);
                world
                    .set(&world.get(&maptyp, "ca").await?, "pre", new_2)
                    .await?;
            }
            let mut each_3 = Each::of(
                world,
                &world
                    .call(
                        &this,
                        "comments",
                        Args::new([world.get(&node, "comment").await?, Val::Int(0)]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let cmnt = thing_4;
                world
                    .call(
                        &world.get(&maptyp, "ca.pre").await?,
                        "append",
                        Args::new([cmnt.clone()]),
                    )
                    .await?;
            }
        }
        if world.is_true(&world.get(&node, "anchor").await?).await? {
            let templated_id = world.look_up("ruamel.yaml.serializer:templated_id").await?;
            if !(world
                .is_true(
                    &world
                        .call(
                            &templated_id,
                            "__call__",
                            Args::new([world.get(&node, "anchor").await?]),
                        )
                        .await?,
                )
                .await?)
            {
                world
                    .call(
                        &maptyp,
                        "yaml_set_anchor",
                        Args::new([world.get(&node, "anchor").await?]),
                    )
                    .await?;
            }
        }
        let [part_5, part_6] = unpack(
            world,
            &Val::tuple([Val::None, world.get(&this, "_sentinel").await?]),
        )
        .await?;
        let mut last_key = part_5;
        let mut last_value = part_6;
        let mut key_s = Val::None;
        let mut key_m = Val::None;
        let mut each_7 = Each::of(world, &world.get(&node, "value").await?).await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let [part_9, part_10] = unpack(world, &thing_8).await?;
            let key_node = part_9;
            let value_node = part_10;
            let mut key = world
                .call(
                    &this,
                    "construct_object",
                    Args::new([key_node.clone()]).with("deep", Val::Bool(true)),
                )
                .await?;
            if !(world
                .is_instance(
                    &key,
                    &world.look_up("ruamel.yaml.constructor:Hashable").await?,
                )
                .await?)
            {
                if world
                    .is_instance(
                        &key,
                        &world
                            .look_up("ruamel.yaml.constructor:MutableSequence")
                            .await?,
                    )
                    .await?
                {
                    key_s = call(
                        world,
                        "ruamel.yaml.constructor:CommentedKeySeq",
                        Args::new([key.clone()]),
                    )
                    .await?;
                    if matches!(world.get(&key_node, "flow_style").await?, Val::Bool(true)) {
                        world
                            .call(
                                &world.get(&key_s, "fa").await?,
                                "set_flow_style",
                                Args::default(),
                            )
                            .await?;
                    } else if matches!(world.get(&key_node, "flow_style").await?, Val::Bool(false))
                    {
                        world
                            .call(
                                &world.get(&key_s, "fa").await?,
                                "set_block_style",
                                Args::default(),
                            )
                            .await?;
                    }
                    world
                        .call(
                            &key_s,
                            "_yaml_set_line_col",
                            Args::new([
                                world.get(&key, "lc.line").await?,
                                world.get(&key, "lc.col").await?,
                            ]),
                        )
                        .await?;
                    key = key_s.clone();
                } else if world
                    .is_instance(
                        &key,
                        &world
                            .look_up("ruamel.yaml.constructor:MutableMapping")
                            .await?,
                    )
                    .await?
                {
                    key_m = call(
                        world,
                        "ruamel.yaml.constructor:CommentedKeyMap",
                        Args::new([key.clone()]),
                    )
                    .await?;
                    if matches!(world.get(&key_node, "flow_style").await?, Val::Bool(true)) {
                        world
                            .call(
                                &world.get(&key_m, "fa").await?,
                                "set_flow_style",
                                Args::default(),
                            )
                            .await?;
                    } else if matches!(world.get(&key_node, "flow_style").await?, Val::Bool(false))
                    {
                        world
                            .call(
                                &world.get(&key_m, "fa").await?,
                                "set_block_style",
                                Args::default(),
                            )
                            .await?;
                    }
                    world
                        .call(
                            &key_m,
                            "_yaml_set_line_col",
                            Args::new([
                                world.get(&key, "lc.line").await?,
                                world.get(&key, "lc.col").await?,
                            ]),
                        )
                        .await?;
                    key = key_m.clone();
                }
            }
            if !(world
                .is_instance(
                    &key,
                    &world.look_up("ruamel.yaml.constructor:Hashable").await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "ruamel.yaml.constructor:ConstructorError",
                        Args::new([
                            text("while constructing a mapping"),
                            world.get(&node, "start_mark").await?,
                            text("found unhashable key"),
                            world.get(&key_node, "start_mark").await?,
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            let value = world
                .call(
                    &this,
                    "construct_object",
                    Args::new([value_node.clone()]).with("deep", deep.clone()),
                )
                .await?;
            if world
                .is_true(
                    &world
                        .call(
                            &this,
                            "check_mapping_key",
                            Args::new([
                                node.clone(),
                                key_node.clone(),
                                maptyp.clone(),
                                key.clone(),
                                value.clone(),
                            ]),
                        )
                        .await?,
                )
                .await?
            {
                if world.is_true(&world.get(&this, "loader").await?).await?
                    && (world.get(&this, "loader.comment_handling").await?.is_none())
                {
                    if world
                        .is_true(&world.get(&key_node, "comment").await?)
                        .await?
                        && (ordered(
                            world,
                            &call(
                                world,
                                "builtins:len",
                                Args::new([world.get(&key_node, "comment").await?]),
                            )
                            .await?,
                            &Val::Int(4),
                            std::cmp::Ordering::is_gt,
                        )
                        .await?)
                        && world
                            .is_true(
                                &item(world, &world.get(&key_node, "comment").await?, &Val::Int(4))
                                    .await?,
                            )
                            .await?
                    {
                        if last_value.is_none() {
                            let new_11 = world
                                .call(
                                    &world.get(&key_node, "comment").await?,
                                    "pop",
                                    Args::new([Val::Int(4)]),
                                )
                                .await?;
                            put_item(
                                world,
                                &world.get(&key_node, "comment").await?,
                                &Val::Int(0),
                                new_11,
                            )
                            .await?;
                            world
                                .call(
                                    &maptyp,
                                    "_yaml_add_comment",
                                    Args::new([world.get(&key_node, "comment").await?])
                                        .with("value", last_key.clone()),
                                )
                                .await?;
                        } else {
                            let new_12 = world
                                .call(
                                    &world.get(&key_node, "comment").await?,
                                    "pop",
                                    Args::new([Val::Int(4)]),
                                )
                                .await?;
                            put_item(
                                world,
                                &world.get(&key_node, "comment").await?,
                                &Val::Int(2),
                                new_12,
                            )
                            .await?;
                            world
                                .call(
                                    &maptyp,
                                    "_yaml_add_comment",
                                    Args::new([world.get(&key_node, "comment").await?])
                                        .with("key", key.clone()),
                                )
                                .await?;
                        }
                        world.set(&key_node, "comment", Val::None).await?;
                    }
                    if world
                        .is_true(&world.get(&key_node, "comment").await?)
                        .await?
                    {
                        world
                            .call(
                                &maptyp,
                                "_yaml_add_comment",
                                Args::new([world.get(&key_node, "comment").await?])
                                    .with("key", key.clone()),
                            )
                            .await?;
                    }
                    if world
                        .is_true(&world.get(&value_node, "comment").await?)
                        .await?
                    {
                        world
                            .call(
                                &maptyp,
                                "_yaml_add_comment",
                                Args::new([world.get(&value_node, "comment").await?])
                                    .with("value", key.clone()),
                            )
                            .await?;
                    }
                } else {
                    if world
                        .is_true(&world.get(&key_node, "comment").await?)
                        .await?
                    {
                        if world
                            .is_true(
                                &item(world, &world.get(&key_node, "comment").await?, &Val::Int(0))
                                    .await?,
                            )
                            .await?
                        {
                            world
                                .call(
                                    &world.get(&maptyp, "ca").await?,
                                    "set",
                                    Args::new([
                                        key.clone(),
                                        world.look_up("ruamel.yaml.constructor:C_KEY_PRE").await?,
                                        item(
                                            world,
                                            &world.get(&key_node, "comment").await?,
                                            &Val::Int(0),
                                        )
                                        .await?,
                                    ]),
                                )
                                .await?;
                        }
                        if world
                            .is_true(
                                &item(world, &world.get(&key_node, "comment").await?, &Val::Int(1))
                                    .await?,
                            )
                            .await?
                        {
                            world
                                .call(
                                    &world.get(&maptyp, "ca").await?,
                                    "set",
                                    Args::new([
                                        key.clone(),
                                        world.look_up("ruamel.yaml.constructor:C_KEY_EOL").await?,
                                        item(
                                            world,
                                            &world.get(&key_node, "comment").await?,
                                            &Val::Int(1),
                                        )
                                        .await?,
                                    ]),
                                )
                                .await?;
                        }
                        if world
                            .is_true(
                                &item(world, &world.get(&key_node, "comment").await?, &Val::Int(2))
                                    .await?,
                            )
                            .await?
                        {
                            world
                                .call(
                                    &world.get(&maptyp, "ca").await?,
                                    "set",
                                    Args::new([
                                        key.clone(),
                                        world.look_up("ruamel.yaml.constructor:C_KEY_POST").await?,
                                        item(
                                            world,
                                            &world.get(&key_node, "comment").await?,
                                            &Val::Int(2),
                                        )
                                        .await?,
                                    ]),
                                )
                                .await?;
                        }
                    }
                    if world
                        .is_true(&world.get(&value_node, "comment").await?)
                        .await?
                    {
                        call(
                            world,
                            "ruamel.yaml.constructor:nprintf",
                            Args::new([
                                text("nc5b"),
                                key.clone(),
                                world.get(&value_node, "comment").await?,
                            ]),
                        )
                        .await?;
                        if world
                            .is_true(
                                &item(
                                    world,
                                    &world.get(&value_node, "comment").await?,
                                    &Val::Int(0),
                                )
                                .await?,
                            )
                            .await?
                        {
                            world
                                .call(
                                    &world.get(&maptyp, "ca").await?,
                                    "set",
                                    Args::new([
                                        key.clone(),
                                        world
                                            .look_up("ruamel.yaml.constructor:C_VALUE_PRE")
                                            .await?,
                                        item(
                                            world,
                                            &world.get(&value_node, "comment").await?,
                                            &Val::Int(0),
                                        )
                                        .await?,
                                    ]),
                                )
                                .await?;
                        }
                        if world
                            .is_true(
                                &item(
                                    world,
                                    &world.get(&value_node, "comment").await?,
                                    &Val::Int(1),
                                )
                                .await?,
                            )
                            .await?
                        {
                            world
                                .call(
                                    &world.get(&maptyp, "ca").await?,
                                    "set",
                                    Args::new([
                                        key.clone(),
                                        world
                                            .look_up("ruamel.yaml.constructor:C_VALUE_EOL")
                                            .await?,
                                        item(
                                            world,
                                            &world.get(&value_node, "comment").await?,
                                            &Val::Int(1),
                                        )
                                        .await?,
                                    ]),
                                )
                                .await?;
                        }
                        if world
                            .is_true(
                                &item(
                                    world,
                                    &world.get(&value_node, "comment").await?,
                                    &Val::Int(2),
                                )
                                .await?,
                            )
                            .await?
                        {
                            world
                                .call(
                                    &world.get(&maptyp, "ca").await?,
                                    "set",
                                    Args::new([
                                        key.clone(),
                                        world
                                            .look_up("ruamel.yaml.constructor:C_VALUE_POST")
                                            .await?,
                                        item(
                                            world,
                                            &world.get(&value_node, "comment").await?,
                                            &Val::Int(2),
                                        )
                                        .await?,
                                    ]),
                                )
                                .await?;
                        }
                    }
                }
                world
                    .call(
                        &maptyp,
                        "_yaml_set_kv_line_col",
                        Args::new([
                            key.clone(),
                            list(vec![
                                world.get(&key_node, "start_mark.line").await?,
                                world.get(&key_node, "start_mark.column").await?,
                                world.get(&value_node, "start_mark.line").await?,
                                world.get(&value_node, "start_mark.column").await?,
                            ]),
                        ]),
                    )
                    .await?;
                put_item(world, &maptyp, &key, value.clone()).await?;
                let [part_13, part_14] =
                    unpack(world, &Val::tuple([key.clone(), value.clone()])).await?;
                last_key = part_13;
                last_value = part_14;
            }
        }
        if world.is_true(&merge_map).await? {
            world
                .call(&maptyp, "add_yaml_merge", Args::new([merge_map.clone()]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.constructor:RoundTripConstructor.construct_setting`
fn round_trip_constructor_construct_setting(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let typ = locals.take("typ");
        let deep = locals.take("deep");
        if !(world
            .is_instance(
                &node,
                &world.look_up("ruamel.yaml.constructor:MappingNode").await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.constructor:ConstructorError",
                    Args::new([
                        Val::None,
                        Val::None,
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("expected a mapping node, but found ");
                            shown_1 +=
                                &shown(world, &world.get(&node, "id").await?, 's', "").await?;
                            Val::from(shown_1)
                        },
                        world.get(&node, "start_mark").await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        if world.is_true(&world.get(&this, "loader").await?).await?
            && (world.get(&this, "loader.comment_handling").await?.is_none())
        {
            if world.is_true(&world.get(&node, "comment").await?).await? {
                world
                    .call(
                        &typ,
                        "_yaml_add_comment",
                        Args::new([item(
                            world,
                            &world.get(&node, "comment").await?,
                            &slice(world, Val::None, Val::Int(2), Val::None).await?,
                        )
                        .await?]),
                    )
                    .await?;
                if ordered(
                    world,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([world.get(&node, "comment").await?]),
                    )
                    .await?,
                    &Val::Int(2),
                    std::cmp::Ordering::is_gt,
                )
                .await?
                {
                    world
                        .call(
                            &typ,
                            "yaml_end_comment_extend",
                            Args::new([item(
                                world,
                                &world.get(&node, "comment").await?,
                                &Val::Int(2),
                            )
                            .await?])
                            .with("clear", Val::Bool(true)),
                        )
                        .await?;
                }
            }
        } else if world.is_true(&world.get(&node, "comment").await?).await? {
            call(
                world,
                "ruamel.yaml.constructor:nprintf",
                Args::new([text("nc6"), world.get(&node, "comment").await?]),
            )
            .await?;
        }
        if world.is_true(&world.get(&node, "anchor").await?).await? {
            let templated_id = world.look_up("ruamel.yaml.serializer:templated_id").await?;
            if !(world
                .is_true(
                    &world
                        .call(
                            &templated_id,
                            "__call__",
                            Args::new([world.get(&node, "anchor").await?]),
                        )
                        .await?,
                )
                .await?)
            {
                world
                    .call(
                        &typ,
                        "yaml_set_anchor",
                        Args::new([world.get(&node, "anchor").await?]),
                    )
                    .await?;
            }
        }
        let mut each_2 = Each::of(world, &world.get(&node, "value").await?).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5] = unpack(world, &thing_3).await?;
            let key_node = part_4;
            let value_node = part_5;
            let mut key = world
                .call(
                    &this,
                    "construct_object",
                    Args::new([key_node.clone()]).with("deep", Val::Bool(true)),
                )
                .await?;
            if !(world
                .is_instance(
                    &key,
                    &world.look_up("ruamel.yaml.constructor:Hashable").await?,
                )
                .await?)
            {
                if world
                    .is_instance(&key, &world.name("builtins:list")?)
                    .await?
                {
                    key = call(world, "builtins:tuple", Args::new([key.clone()])).await?;
                }
            }
            if !(world
                .is_instance(
                    &key,
                    &world.look_up("ruamel.yaml.constructor:Hashable").await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "ruamel.yaml.constructor:ConstructorError",
                        Args::new([
                            text("while constructing a mapping"),
                            world.get(&node, "start_mark").await?,
                            text("found unhashable key"),
                            world.get(&key_node, "start_mark").await?,
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            let _value = world
                .call(
                    &this,
                    "construct_object",
                    Args::new([value_node.clone()]).with("deep", deep.clone()),
                )
                .await?;
            world
                .call(
                    &this,
                    "check_set_key",
                    Args::new([node.clone(), key_node.clone(), typ.clone(), key.clone()]),
                )
                .await?;
            if world.is_true(&world.get(&this, "loader").await?).await?
                && (world.get(&this, "loader.comment_handling").await?.is_none())
            {
                if world
                    .is_true(&world.get(&key_node, "comment").await?)
                    .await?
                {
                    world
                        .call(
                            &typ,
                            "_yaml_add_comment",
                            Args::new([world.get(&key_node, "comment").await?])
                                .with("key", key.clone()),
                        )
                        .await?;
                }
                if world
                    .is_true(&world.get(&value_node, "comment").await?)
                    .await?
                {
                    world
                        .call(
                            &typ,
                            "_yaml_add_comment",
                            Args::new([world.get(&value_node, "comment").await?])
                                .with("value", key.clone()),
                        )
                        .await?;
                }
            } else {
                if world
                    .is_true(&world.get(&key_node, "comment").await?)
                    .await?
                {
                    call(
                        world,
                        "ruamel.yaml.constructor:nprintf",
                        Args::new([text("nc7a"), world.get(&key_node, "comment").await?]),
                    )
                    .await?;
                }
                if world
                    .is_true(&world.get(&value_node, "comment").await?)
                    .await?
                {
                    call(
                        world,
                        "ruamel.yaml.constructor:nprintf",
                        Args::new([text("nc7b"), world.get(&value_node, "comment").await?]),
                    )
                    .await?;
                }
            }
            world.call(&typ, "add", Args::new([key.clone()])).await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.constructor:RoundTripConstructor.construct_yaml_seq`
fn round_trip_constructor_construct_yaml_seq(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let data = call(
            world,
            "ruamel.yaml.constructor:CommentedSeq",
            Args::default(),
        )
        .await?;
        world
            .call(
                &data,
                "_yaml_set_line_col",
                Args::new([
                    world.get(&node, "start_mark.line").await?,
                    world.get(&node, "start_mark.column").await?,
                ]),
            )
            .await?;
        locals.give(data.clone()).await?;
        world
            .call(
                &data,
                "extend",
                Args::new([world
                    .call(
                        &this,
                        "construct_rt_sequence",
                        Args::new([node.clone(), data.clone()]),
                    )
                    .await?]),
            )
            .await?;
        world
            .call(
                &this,
                "set_collection_style",
                Args::new([data.clone(), node.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.constructor:RoundTripConstructor.construct_yaml_map`
fn round_trip_constructor_construct_yaml_map(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let data = call(
            world,
            "ruamel.yaml.constructor:CommentedMap",
            Args::default(),
        )
        .await?;
        world
            .call(
                &data,
                "_yaml_set_line_col",
                Args::new([
                    world.get(&node, "start_mark.line").await?,
                    world.get(&node, "start_mark.column").await?,
                ]),
            )
            .await?;
        locals.give(data.clone()).await?;
        world
            .call(
                &this,
                "construct_mapping",
                Args::new([node.clone(), data.clone()]).with("deep", Val::Bool(true)),
            )
            .await?;
        world
            .call(
                &this,
                "set_collection_style",
                Args::new([data.clone(), node.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.constructor:RoundTripConstructor.set_collection_style`
fn round_trip_constructor_set_collection_style(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        let node = locals.take("node");
        if equal(
            world,
            &call(world, "builtins:len", Args::new([data.clone()])).await?,
            &Val::Int(0),
        )
        .await?
        {
            return Ok(Val::None);
        }
        if matches!(world.get(&node, "flow_style").await?, Val::Bool(true)) {
            world
                .call(
                    &world.get(&data, "fa").await?,
                    "set_flow_style",
                    Args::default(),
                )
                .await?;
        } else if matches!(world.get(&node, "flow_style").await?, Val::Bool(false)) {
            world
                .call(
                    &world.get(&data, "fa").await?,
                    "set_block_style",
                    Args::default(),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.constructor:RoundTripConstructor.construct_yaml_object`
fn round_trip_constructor_construct_yaml_object(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let cls = locals.take("cls");
        let is_dataclass = world.look_up("dataclasses:is_dataclass").await?;
        let initvar = world.look_up("dataclasses:InitVar").await?;
        let missing = world.look_up("dataclasses:MISSING").await?;
        let data = world
            .call(&cls, "__new__", Args::new([cls.clone()]))
            .await?;
        locals.give(data.clone()).await?;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([data.clone(), text("__setstate__")]),
                )
                .await?,
            )
            .await?
        {
            let state = world
                .call(
                    &world
                        .look_up("ruamel.yaml.constructor:SafeConstructor")
                        .await?,
                    "construct_mapping",
                    Args::new([this.clone(), node.clone()]).with("deep", Val::Bool(true)),
                )
                .await?;
            world
                .call(&data, "__setstate__", Args::new([state.clone()]))
                .await?;
        } else if world
            .is_true(
                &world
                    .call(&is_dataclass, "__call__", Args::new([data.clone()]))
                    .await?,
            )
            .await?
        {
            let mapping = world
                .call(
                    &world
                        .look_up("ruamel.yaml.constructor:SafeConstructor")
                        .await?,
                    "construct_mapping",
                    Args::new([this.clone(), node.clone()]).with("deep", Val::Bool(true)),
                )
                .await?;
            let init_var_defaults = NewDict::default().done();
            let mut field = Val::None;
            let mut each_1 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&data, "__dataclass_fields__").await?,
                        "values",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                field = thing_2;
                if (world
                    .is_instance(&world.get(&field, "type").await?, &initvar)
                    .await?
                    || (is_same(&world.get(&field, "type").await?, &initvar))
                    || (world
                        .is_instance(
                            &world.get(&field, "type").await?,
                            &world.name("builtins:str")?,
                        )
                        .await?
                        && world
                            .is_true(
                                &world
                                    .call(
                                        &world.get(&field, "type").await?,
                                        "startswith",
                                        Args::new([text("InitVar")]),
                                    )
                                    .await?,
                            )
                            .await?))
                    && (!is_same(&world.get(&field, "default").await?, &missing))
                {
                    let new_3 = world.get(&field, "default").await?;
                    put_item(
                        world,
                        &init_var_defaults,
                        &world.get(&field, "name").await?,
                        new_3,
                    )
                    .await?;
                }
            }
            let mut each_4 = Each::of(
                world,
                &world.call(&mapping, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7] = unpack(world, &thing_5).await?;
                let attr = part_6;
                let value = part_7;
                if !contains(world, &init_var_defaults, &attr).await? {
                    call(
                        world,
                        "builtins:setattr",
                        Args::new([data.clone(), attr.clone(), value.clone()]),
                    )
                    .await?;
                }
            }
            let post_init = call(
                world,
                "builtins:getattr",
                Args::new([data.clone(), text("__post_init__"), Val::None]),
            )
            .await?;
            if !post_init.is_none() {
                let kw = NewDict::default().done();
                let mut each_8 = Each::of(
                    world,
                    &world
                        .call(&init_var_defaults, "items", Args::default())
                        .await?,
                )
                .await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    let [part_10, part_11] = unpack(world, &thing_9).await?;
                    let name = part_10;
                    let default = part_11;
                    put_item(
                        world,
                        &kw,
                        &name,
                        world
                            .call(&mapping, "get", Args::new([name.clone(), default.clone()]))
                            .await?,
                    )
                    .await?;
                }
                world
                    .call(
                        &post_init,
                        "__call__",
                        Args::default().all_named(&kw, world).await?,
                    )
                    .await?;
            }
            let mut each_12 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&data, "__dataclass_fields__").await?,
                        "values",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_13) = each_12.next(world).await? {
                field = thing_13;
                if (!contains(world, &mapping, &world.get(&field, "name").await?).await?)
                    && (!is_same(&world.get(&field, "default_factory").await?, &missing))
                {
                    call(
                        world,
                        "builtins:setattr",
                        Args::new([
                            data.clone(),
                            world.get(&field, "name").await?,
                            world
                                .call(&field, "default_factory", Args::default())
                                .await?,
                        ]),
                    )
                    .await?;
                }
            }
        } else {
            let state = world
                .call(
                    &world
                        .look_up("ruamel.yaml.constructor:SafeConstructor")
                        .await?,
                    "construct_mapping",
                    Args::new([this.clone(), node.clone()]),
                )
                .await?;
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([data.clone(), text("__attrs_attrs__")]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &data,
                        "__init__",
                        Args::default().all_named(&state, world).await?,
                    )
                    .await?;
            } else {
                world
                    .call(
                        &world.get(&data, "__dict__").await?,
                        "update",
                        Args::new([state.clone()]),
                    )
                    .await?;
            }
        }
        if world.is_true(&world.get(&node, "anchor").await?).await? {
            let templated_id = world.look_up("ruamel.yaml.serializer:templated_id").await?;
            let anchor = world.look_up("ruamel.yaml.anchor:Anchor").await?;
            if !(world
                .is_true(
                    &world
                        .call(
                            &templated_id,
                            "__call__",
                            Args::new([world.get(&node, "anchor").await?]),
                        )
                        .await?,
                )
                .await?)
            {
                let mut a = Val::None;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "builtins:hasattr",
                            Args::new([data.clone(), world.get(&anchor, "attrib").await?]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    a = world.call(&anchor, "__call__", Args::default()).await?;
                    call(
                        world,
                        "builtins:setattr",
                        Args::new([data.clone(), world.get(&anchor, "attrib").await?, a.clone()]),
                    )
                    .await?;
                } else {
                    a = call(
                        world,
                        "builtins:getattr",
                        Args::new([data.clone(), world.get(&anchor, "attrib").await?]),
                    )
                    .await?;
                }
                world
                    .set(&a, "value", world.get(&node, "anchor").await?)
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.constructor:RoundTripConstructor.construct_yaml_omap`
fn round_trip_constructor_construct_yaml_omap(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let omap = call(
            world,
            "ruamel.yaml.constructor:CommentedOrderedMap",
            Args::default(),
        )
        .await?;
        world
            .call(
                &omap,
                "_yaml_set_line_col",
                Args::new([
                    world.get(&node, "start_mark.line").await?,
                    world.get(&node, "start_mark.column").await?,
                ]),
            )
            .await?;
        if matches!(world.get(&node, "flow_style").await?, Val::Bool(true)) {
            world
                .call(
                    &world.get(&omap, "fa").await?,
                    "set_flow_style",
                    Args::default(),
                )
                .await?;
        } else if matches!(world.get(&node, "flow_style").await?, Val::Bool(false)) {
            world
                .call(
                    &world.get(&omap, "fa").await?,
                    "set_block_style",
                    Args::default(),
                )
                .await?;
        }
        locals.give(omap.clone()).await?;
        if world.is_true(&world.get(&this, "loader").await?).await?
            && (world.get(&this, "loader.comment_handling").await?.is_none())
        {
            if world.is_true(&world.get(&node, "comment").await?).await? {
                world
                    .call(
                        &omap,
                        "_yaml_add_comment",
                        Args::new([item(
                            world,
                            &world.get(&node, "comment").await?,
                            &slice(world, Val::None, Val::Int(2), Val::None).await?,
                        )
                        .await?]),
                    )
                    .await?;
                if ordered(
                    world,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([world.get(&node, "comment").await?]),
                    )
                    .await?,
                    &Val::Int(2),
                    std::cmp::Ordering::is_gt,
                )
                .await?
                {
                    world
                        .call(
                            &omap,
                            "yaml_end_comment_extend",
                            Args::new([item(
                                world,
                                &world.get(&node, "comment").await?,
                                &Val::Int(2),
                            )
                            .await?])
                            .with("clear", Val::Bool(true)),
                        )
                        .await?;
                }
            }
        } else if world.is_true(&world.get(&node, "comment").await?).await? {
            call(
                world,
                "ruamel.yaml.constructor:nprintf",
                Args::new([text("nc8"), world.get(&node, "comment").await?]),
            )
            .await?;
        }
        if !(world
            .is_instance(
                &node,
                &world
                    .look_up("ruamel.yaml.constructor:SequenceNode")
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.constructor:ConstructorError",
                    Args::new([
                        text("while constructing an ordered map"),
                        world.get(&node, "start_mark").await?,
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("expected a sequence, but found ");
                            shown_1 +=
                                &shown(world, &world.get(&node, "id").await?, 's', "").await?;
                            Val::from(shown_1)
                        },
                        world.get(&node, "start_mark").await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        let mut each_2 = Each::of(world, &world.get(&node, "value").await?).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let subnode = thing_3;
            if !(world
                .is_instance(
                    &subnode,
                    &world.look_up("ruamel.yaml.constructor:MappingNode").await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "ruamel.yaml.constructor:ConstructorError",
                        Args::new([
                            text("while constructing an ordered map"),
                            world.get(&node, "start_mark").await?,
                            {
                                let mut shown_4 = String::new();
                                shown_4.push_str("expected a mapping of length 1, but found ");
                                shown_4 +=
                                    &shown(world, &world.get(&subnode, "id").await?, 's', "")
                                        .await?;
                                Val::from(shown_4)
                            },
                            world.get(&subnode, "start_mark").await?,
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            if !equal(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&subnode, "value").await?]),
                )
                .await?,
                &Val::Int(1),
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "ruamel.yaml.constructor:ConstructorError",
                        Args::new([
                            text("while constructing an ordered map"),
                            world.get(&node, "start_mark").await?,
                            {
                                let mut shown_5 = String::new();
                                shown_5.push_str("expected a single mapping item, but found ");
                                shown_5 += &shown(
                                    world,
                                    &call(
                                        world,
                                        "builtins:len",
                                        Args::new([world.get(&subnode, "value").await?]),
                                    )
                                    .await?,
                                    ' ',
                                    "d",
                                )
                                .await?;
                                shown_5.push_str(" items");
                                Val::from(shown_5)
                            },
                            world.get(&subnode, "start_mark").await?,
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            let [part_6, part_7] = unpack(
                world,
                &item(world, &world.get(&subnode, "value").await?, &Val::Int(0)).await?,
            )
            .await?;
            let key_node = part_6;
            let value_node = part_7;
            let key = world
                .call(&this, "construct_object", Args::new([key_node.clone()]))
                .await?;
            if !(!contains(world, &omap, &key).await?) {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
            let value = world
                .call(&this, "construct_object", Args::new([value_node.clone()]))
                .await?;
            if world.is_true(&world.get(&this, "loader").await?).await?
                && (world.get(&this, "loader.comment_handling").await?.is_none())
            {
                if world
                    .is_true(&world.get(&key_node, "comment").await?)
                    .await?
                {
                    world
                        .call(
                            &omap,
                            "_yaml_add_comment",
                            Args::new([world.get(&key_node, "comment").await?])
                                .with("key", key.clone()),
                        )
                        .await?;
                }
                if world
                    .is_true(&world.get(&subnode, "comment").await?)
                    .await?
                {
                    world
                        .call(
                            &omap,
                            "_yaml_add_comment",
                            Args::new([world.get(&subnode, "comment").await?])
                                .with("key", key.clone()),
                        )
                        .await?;
                }
                if world
                    .is_true(&world.get(&value_node, "comment").await?)
                    .await?
                {
                    world
                        .call(
                            &omap,
                            "_yaml_add_comment",
                            Args::new([world.get(&value_node, "comment").await?])
                                .with("value", key.clone()),
                        )
                        .await?;
                }
            } else {
                if world
                    .is_true(&world.get(&key_node, "comment").await?)
                    .await?
                {
                    call(
                        world,
                        "ruamel.yaml.constructor:nprintf",
                        Args::new([text("nc9a"), world.get(&key_node, "comment").await?]),
                    )
                    .await?;
                }
                if world
                    .is_true(&world.get(&subnode, "comment").await?)
                    .await?
                {
                    call(
                        world,
                        "ruamel.yaml.constructor:nprintf",
                        Args::new([text("nc9b"), world.get(&subnode, "comment").await?]),
                    )
                    .await?;
                }
                if world
                    .is_true(&world.get(&value_node, "comment").await?)
                    .await?
                {
                    call(
                        world,
                        "ruamel.yaml.constructor:nprintf",
                        Args::new([text("nc9c"), world.get(&value_node, "comment").await?]),
                    )
                    .await?;
                }
            }
            put_item(world, &omap, &key, value.clone()).await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.constructor:RoundTripConstructor.construct_yaml_set`
fn round_trip_constructor_construct_yaml_set(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let data = call(
            world,
            "ruamel.yaml.constructor:CommentedSet",
            Args::default(),
        )
        .await?;
        world
            .call(
                &data,
                "_yaml_set_line_col",
                Args::new([
                    world.get(&node, "start_mark.line").await?,
                    world.get(&node, "start_mark.column").await?,
                ]),
            )
            .await?;
        if matches!(world.get(&node, "flow_style").await?, Val::Bool(true)) {
            world
                .call(
                    &world.get(&data, "fa").await?,
                    "set_flow_style",
                    Args::default(),
                )
                .await?;
        } else if matches!(world.get(&node, "flow_style").await?, Val::Bool(false)) {
            world
                .call(
                    &world.get(&data, "fa").await?,
                    "set_block_style",
                    Args::default(),
                )
                .await?;
        }
        locals.give(data.clone()).await?;
        world
            .call(
                &this,
                "construct_setting",
                Args::new([node.clone(), data.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.constructor:RoundTripConstructor.construct_unknown`
fn round_trip_constructor_construct_unknown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let mut done_1 = block(async {
            if world
                .is_instance(
                    &node,
                    &world.look_up("ruamel.yaml.constructor:MappingNode").await?,
                )
                .await?
            {
                let data = call(
                    world,
                    "ruamel.yaml.constructor:CommentedMap",
                    Args::default(),
                )
                .await?;
                world
                    .call(
                        &data,
                        "_yaml_set_line_col",
                        Args::new([
                            world.get(&node, "start_mark.line").await?,
                            world.get(&node, "start_mark.column").await?,
                        ]),
                    )
                    .await?;
                if matches!(world.get(&node, "flow_style").await?, Val::Bool(true)) {
                    world
                        .call(
                            &world.get(&data, "fa").await?,
                            "set_flow_style",
                            Args::default(),
                        )
                        .await?;
                } else if matches!(world.get(&node, "flow_style").await?, Val::Bool(false)) {
                    world
                        .call(
                            &world.get(&data, "fa").await?,
                            "set_block_style",
                            Args::default(),
                        )
                        .await?;
                }
                world
                    .call(
                        &data,
                        "yaml_set_ctag",
                        Args::new([world.get(&node, "ctag").await?]),
                    )
                    .await?;
                locals.give(data.clone()).await?;
                if world.is_true(&world.get(&node, "anchor").await?).await? {
                    let templated_id = world.look_up("ruamel.yaml.serializer:templated_id").await?;
                    if !(world
                        .is_true(
                            &world
                                .call(
                                    &templated_id,
                                    "__call__",
                                    Args::new([world.get(&node, "anchor").await?]),
                                )
                                .await?,
                        )
                        .await?)
                    {
                        world
                            .call(
                                &data,
                                "yaml_set_anchor",
                                Args::new([world.get(&node, "anchor").await?]),
                            )
                            .await?;
                    }
                }
                world
                    .call(
                        &this,
                        "construct_mapping",
                        Args::new([node.clone(), data.clone()]),
                    )
                    .await?;
                return Ok(Flow::Return(Val::None));
            } else if world
                .is_instance(
                    &node,
                    &world.look_up("ruamel.yaml.constructor:ScalarNode").await?,
                )
                .await?
            {
                let data2 = call(
                    world,
                    "ruamel.yaml.constructor:TaggedScalar",
                    Args::default(),
                )
                .await?;
                world
                    .set(
                        &data2,
                        "value",
                        world
                            .call(&this, "construct_scalar", Args::new([node.clone()]))
                            .await?,
                    )
                    .await?;
                world
                    .set(&data2, "style", world.get(&node, "style").await?)
                    .await?;
                world
                    .call(
                        &data2,
                        "yaml_set_ctag",
                        Args::new([world.get(&node, "ctag").await?]),
                    )
                    .await?;
                locals.give(data2.clone()).await?;
                if world.is_true(&world.get(&node, "anchor").await?).await? {
                    let templated_id = world.look_up("ruamel.yaml.serializer:templated_id").await?;
                    if !(world
                        .is_true(
                            &world
                                .call(
                                    &templated_id,
                                    "__call__",
                                    Args::new([world.get(&node, "anchor").await?]),
                                )
                                .await?,
                        )
                        .await?)
                    {
                        world
                            .call(
                                &data2,
                                "yaml_set_anchor",
                                Args::new([world.get(&node, "anchor").await?])
                                    .with("always_dump", Val::Bool(true)),
                            )
                            .await?;
                    }
                }
                return Ok(Flow::Return(Val::None));
            } else if world
                .is_instance(
                    &node,
                    &world
                        .look_up("ruamel.yaml.constructor:SequenceNode")
                        .await?,
                )
                .await?
            {
                let data3 = call(
                    world,
                    "ruamel.yaml.constructor:CommentedSeq",
                    Args::default(),
                )
                .await?;
                world
                    .call(
                        &data3,
                        "_yaml_set_line_col",
                        Args::new([
                            world.get(&node, "start_mark.line").await?,
                            world.get(&node, "start_mark.column").await?,
                        ]),
                    )
                    .await?;
                if matches!(world.get(&node, "flow_style").await?, Val::Bool(true)) {
                    world
                        .call(
                            &world.get(&data3, "fa").await?,
                            "set_flow_style",
                            Args::default(),
                        )
                        .await?;
                } else if matches!(world.get(&node, "flow_style").await?, Val::Bool(false)) {
                    world
                        .call(
                            &world.get(&data3, "fa").await?,
                            "set_block_style",
                            Args::default(),
                        )
                        .await?;
                }
                world
                    .call(
                        &data3,
                        "yaml_set_ctag",
                        Args::new([world.get(&node, "ctag").await?]),
                    )
                    .await?;
                locals.give(data3.clone()).await?;
                if world.is_true(&world.get(&node, "anchor").await?).await? {
                    let templated_id = world.look_up("ruamel.yaml.serializer:templated_id").await?;
                    if !(world
                        .is_true(
                            &world
                                .call(
                                    &templated_id,
                                    "__call__",
                                    Args::new([world.get(&node, "anchor").await?]),
                                )
                                .await?,
                        )
                        .await?)
                    {
                        world
                            .call(
                                &data3,
                                "yaml_set_anchor",
                                Args::new([world.get(&node, "anchor").await?]),
                            )
                            .await?;
                    }
                }
                world
                    .call(
                        &data3,
                        "extend",
                        Args::new([world
                            .call(&this, "construct_sequence", Args::new([node.clone()]))
                            .await?]),
                    )
                    .await?;
                return Ok(Flow::Return(Val::None));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        return Err(raised(
            world,
            &call(
                world,
                "ruamel.yaml.constructor:ConstructorError",
                Args::new([
                    Val::None,
                    Val::None,
                    {
                        let mut shown_3 = String::new();
                        shown_3.push_str("could not determine a constructor for the tag ");
                        shown_3 += &shown(world, &world.get(&node, "tag").await?, 'r', "").await?;
                        Val::from(shown_3)
                    },
                    world.get(&node, "start_mark").await?,
                ]),
            )
            .await?,
        )
        .await);
    })
}

/// `ruamel.yaml.constructor:RoundTripConstructor.construct_yaml_timestamp`
fn round_trip_constructor_construct_yaml_timestamp(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let mut values = locals.take("values");
        let mut match_ = Val::None;
        let mut done_1 = block(async {
            match_ = world
                .call(
                    &world.get(&this, "timestamp_regexp").await?,
                    "match",
                    Args::new([world.get(&node, "value").await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:TypeError")?).await? {
                done_1 = block(async {
                    match_ = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        if match_.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.constructor:ConstructorError",
                    Args::new([
                        Val::None,
                        Val::None,
                        {
                            let mut shown_3 = String::new();
                            shown_3.push_str("failed to construct timestamp from \"");
                            shown_3 +=
                                &shown(world, &world.get(&node, "value").await?, ' ', "").await?;
                            shown_3.push_str("\"");
                            Val::from(shown_3)
                        },
                        world.get(&node, "start_mark").await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        values = world.call(&match_, "groupdict", Args::default()).await?;
        if !(world
            .is_true(&item(world, &values, &text("hour")).await?)
            .await?)
        {
            return call(
                world,
                "ruamel.yaml.constructor:create_timestamp",
                Args::default().all_named(&values, world).await?,
            )
            .await;
        }
        let mut each_4 = Each::of(
            world,
            &list(vec![
                text("t"),
                text("tz_sign"),
                text("tz_hour"),
                text("tz_minute"),
            ]),
        )
        .await?;
        let is_ended_7 = 'whole_6: {
            while let Some(thing_5) = each_4.next(world).await? {
                let part = thing_5;
                if world.is_true(&item(world, &values, &part).await?).await? {
                    break 'whole_6 false;
                }
            }
            true
        };
        if is_ended_7 {
            return call(
                world,
                "ruamel.yaml.constructor:create_timestamp",
                Args::default().all_named(&values, world).await?,
            )
            .await;
        }
        let dd = call(
            world,
            "ruamel.yaml.constructor:create_timestamp",
            Args::default().all_named(&values, world).await?,
        )
        .await?;
        let mut delta = Val::None;
        if world
            .is_true(&item(world, &values, &text("tz_sign")).await?)
            .await?
        {
            let hours = item(world, &values, &text("tz_hour")).await?;
            let tz_hour = call(world, "builtins:int", Args::new([hours.clone()])).await?;
            let minutes = item(world, &values, &text("tz_minute")).await?;
            let tz_minute = if world.is_true(&minutes).await? {
                call(world, "builtins:int", Args::new([minutes.clone()])).await?
            } else {
                Val::Int(0)
            };
            delta = call(
                world,
                "ruamel.yaml.constructor:TimeDelta",
                Args::default()
                    .with("hours", tz_hour.clone())
                    .with("minutes", tz_minute.clone()),
            )
            .await?;
            if equal(
                world,
                &item(world, &values, &text("tz_sign")).await?,
                &text("-"),
            )
            .await?
            {
                delta = negative(world, &delta).await?;
            }
        }
        let mut data = Val::None;
        if world
            .is_instance(&dd, &world.look_up("datetime:datetime").await?)
            .await?
        {
            data = call(
                world,
                "ruamel.yaml.constructor:TimeStamp",
                Args::new([
                    world.get(&dd, "year").await?,
                    world.get(&dd, "month").await?,
                    world.get(&dd, "day").await?,
                    world.get(&dd, "hour").await?,
                    world.get(&dd, "minute").await?,
                    world.get(&dd, "second").await?,
                    world.get(&dd, "microsecond").await?,
                    world.get(&dd, "tzinfo").await?,
                ]),
            )
            .await?;
        } else {
            data = call(
                world,
                "ruamel.yaml.constructor:TimeStamp",
                Args::new([
                    world.get(&dd, "year").await?,
                    world.get(&dd, "month").await?,
                    world.get(&dd, "day").await?,
                    Val::Int(0),
                    Val::Int(0),
                    Val::Int(0),
                    Val::Int(0),
                ]),
            )
            .await?;
            return Ok(data.clone());
        }
        if world.is_true(&delta).await? {
            let new_8 = delta.clone();
            put_item(
                world,
                &world.get(&data, "_yaml").await?,
                &text("delta"),
                new_8,
            )
            .await?;
            let mut tz = op(
                world,
                Op::Add,
                &item(world, &values, &text("tz_sign")).await?,
                &item(world, &values, &text("tz_hour")).await?,
            )
            .await?;
            if world
                .is_true(&item(world, &values, &text("tz_minute")).await?)
                .await?
            {
                tz = change(
                    world,
                    Op::Add,
                    &tz,
                    &op(
                        world,
                        Op::Add,
                        &text(":"),
                        &item(world, &values, &text("tz_minute")).await?,
                    )
                    .await?,
                )
                .await?;
            }
            let new_9 = tz.clone();
            put_item(world, &world.get(&data, "_yaml").await?, &text("tz"), new_9).await?;
        } else if world
            .is_true(&item(world, &values, &text("tz")).await?)
            .await?
        {
            let new_10 = item(world, &values, &text("tz")).await?;
            put_item(
                world,
                &world.get(&data, "_yaml").await?,
                &text("tz"),
                new_10,
            )
            .await?;
        }
        if world
            .is_true(&item(world, &values, &text("t")).await?)
            .await?
        {
            let new_11 = Val::Bool(true);
            put_item(world, &world.get(&data, "_yaml").await?, &text("t"), new_11).await?;
        }
        Ok(data.clone())
    })
}

/// `ruamel.yaml.constructor:RoundTripConstructor.construct_yaml_sbool`
fn round_trip_constructor_construct_yaml_sbool(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let b = world
            .call(
                &world
                    .look_up("ruamel.yaml.constructor:SafeConstructor")
                    .await?,
                "construct_yaml_bool",
                Args::new([this.clone(), node.clone()]),
            )
            .await?;
        if world.is_true(&world.get(&node, "anchor").await?).await? {
            return call(
                world,
                "ruamel.yaml.constructor:ScalarBoolean",
                Args::new([b.clone()]).with("anchor", world.get(&node, "anchor").await?),
            )
            .await;
        }
        Ok(b.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "ruamel.yaml.constructor:BaseConstructor.__init__",
        base_constructor_init
    ),
    code!(
        "ruamel.yaml.constructor:BaseConstructor.composer",
        base_constructor_composer
    ),
    code!(
        "ruamel.yaml.constructor:BaseConstructor.resolver",
        base_constructor_resolver
    ),
    code!(
        "ruamel.yaml.constructor:BaseConstructor.scanner",
        base_constructor_scanner
    ),
    code!(
        "ruamel.yaml.constructor:BaseConstructor.check_data",
        base_constructor_check_data
    ),
    code!(
        "ruamel.yaml.constructor:BaseConstructor.get_data",
        base_constructor_get_data
    ),
    code!(
        "ruamel.yaml.constructor:BaseConstructor.get_single_data",
        base_constructor_get_single_data
    ),
    code!(
        "ruamel.yaml.constructor:BaseConstructor.construct_document",
        base_constructor_construct_document
    ),
    code!(
        "ruamel.yaml.constructor:BaseConstructor.construct_object",
        base_constructor_construct_object
    ),
    code!(
        "ruamel.yaml.constructor:BaseConstructor.construct_non_recursive_object",
        base_constructor_construct_non_recursive_object
    ),
    code!(
        "ruamel.yaml.constructor:BaseConstructor.construct_scalar",
        base_constructor_construct_scalar
    ),
    code!(
        "ruamel.yaml.constructor:BaseConstructor.construct_sequence",
        base_constructor_construct_sequence
    ),
    code!(
        "ruamel.yaml.constructor:BaseConstructor.construct_mapping",
        base_constructor_construct_mapping
    ),
    code!(
        "ruamel.yaml.constructor:BaseConstructor.check_mapping_key",
        base_constructor_check_mapping_key
    ),
    code!(
        "ruamel.yaml.constructor:BaseConstructor.check_set_key",
        base_constructor_check_set_key
    ),
    code!(
        "ruamel.yaml.constructor:BaseConstructor.construct_pairs",
        base_constructor_construct_pairs
    ),
    code!(
        "ruamel.yaml.constructor:BaseConstructor.add_constructor",
        base_constructor_add_constructor
    ),
    code!(
        "ruamel.yaml.constructor:BaseConstructor.add_multi_constructor",
        base_constructor_add_multi_constructor
    ),
    code!(
        "ruamel.yaml.constructor:BaseConstructor.add_default_constructor",
        base_constructor_add_default_constructor
    ),
    code!(
        "ruamel.yaml.constructor:SafeConstructor.construct_scalar",
        safe_constructor_construct_scalar
    ),
    code!(
        "ruamel.yaml.constructor:SafeConstructor.flatten_mapping",
        safe_constructor_flatten_mapping
    ),
    code!(
        "ruamel.yaml.constructor:SafeConstructor.construct_mapping",
        safe_constructor_construct_mapping
    ),
    code!(
        "ruamel.yaml.constructor:SafeConstructor.construct_yaml_null",
        safe_constructor_construct_yaml_null
    ),
    code!(
        "ruamel.yaml.constructor:SafeConstructor.construct_yaml_bool",
        safe_constructor_construct_yaml_bool
    ),
    code!(
        "ruamel.yaml.constructor:SafeConstructor.construct_yaml_int",
        safe_constructor_construct_yaml_int
    ),
    code!(
        "ruamel.yaml.constructor:SafeConstructor.construct_yaml_float",
        safe_constructor_construct_yaml_float
    ),
    code!(
        "ruamel.yaml.constructor:SafeConstructor.construct_yaml_binary",
        safe_constructor_construct_yaml_binary
    ),
    code!(
        "ruamel.yaml.constructor:SafeConstructor.construct_yaml_timestamp",
        safe_constructor_construct_yaml_timestamp
    ),
    code!(
        "ruamel.yaml.constructor:SafeConstructor.construct_yaml_omap",
        safe_constructor_construct_yaml_omap
    ),
    code!(
        "ruamel.yaml.constructor:SafeConstructor.construct_yaml_pairs",
        safe_constructor_construct_yaml_pairs
    ),
    code!(
        "ruamel.yaml.constructor:SafeConstructor.construct_yaml_set",
        safe_constructor_construct_yaml_set
    ),
    code!(
        "ruamel.yaml.constructor:SafeConstructor.construct_yaml_str",
        safe_constructor_construct_yaml_str
    ),
    code!(
        "ruamel.yaml.constructor:SafeConstructor.construct_yaml_seq",
        safe_constructor_construct_yaml_seq
    ),
    code!(
        "ruamel.yaml.constructor:SafeConstructor.construct_yaml_map",
        safe_constructor_construct_yaml_map
    ),
    code!(
        "ruamel.yaml.constructor:SafeConstructor.construct_yaml_object",
        safe_constructor_construct_yaml_object
    ),
    code!(
        "ruamel.yaml.constructor:SafeConstructor.construct_undefined",
        safe_constructor_construct_undefined
    ),
    code!(
        "ruamel.yaml.constructor:Constructor.construct_python_str",
        constructor_construct_python_str
    ),
    code!(
        "ruamel.yaml.constructor:Constructor.construct_python_unicode",
        constructor_construct_python_unicode
    ),
    code!(
        "ruamel.yaml.constructor:Constructor.construct_python_bytes",
        constructor_construct_python_bytes
    ),
    code!(
        "ruamel.yaml.constructor:Constructor.construct_python_long",
        constructor_construct_python_long
    ),
    code!(
        "ruamel.yaml.constructor:Constructor.construct_python_complex",
        constructor_construct_python_complex
    ),
    code!(
        "ruamel.yaml.constructor:Constructor.construct_python_tuple",
        constructor_construct_python_tuple
    ),
    code!(
        "ruamel.yaml.constructor:Constructor.find_python_module",
        constructor_find_python_module
    ),
    code!(
        "ruamel.yaml.constructor:Constructor.find_python_name",
        constructor_find_python_name
    ),
    code!(
        "ruamel.yaml.constructor:Constructor.construct_python_name",
        constructor_construct_python_name
    ),
    code!(
        "ruamel.yaml.constructor:Constructor.construct_python_module",
        constructor_construct_python_module
    ),
    code!(
        "ruamel.yaml.constructor:Constructor.make_python_instance",
        constructor_make_python_instance
    ),
    code!(
        "ruamel.yaml.constructor:Constructor.set_python_instance_state",
        constructor_set_python_instance_state
    ),
    code!(
        "ruamel.yaml.constructor:Constructor.construct_python_object",
        constructor_construct_python_object
    ),
    code!(
        "ruamel.yaml.constructor:Constructor.construct_python_object_apply",
        constructor_construct_python_object_apply
    ),
    code!(
        "ruamel.yaml.constructor:Constructor.construct_python_object_new",
        constructor_construct_python_object_new
    ),
    code!(
        "ruamel.yaml.constructor:Constructor.add_default_constructor",
        constructor_add_default_constructor
    ),
    code!(
        "ruamel.yaml.constructor:RoundTripConstructor.comment",
        round_trip_constructor_comment
    ),
    code!(
        "ruamel.yaml.constructor:RoundTripConstructor.comments",
        round_trip_constructor_comments
    ),
    code!(
        "ruamel.yaml.constructor:RoundTripConstructor.construct_scalar",
        round_trip_constructor_construct_scalar
    ),
    code!(
        "ruamel.yaml.constructor:RoundTripConstructor.construct_yaml_int",
        round_trip_constructor_construct_yaml_int
    ),
    code!(
        "ruamel.yaml.constructor:RoundTripConstructor.construct_yaml_float",
        round_trip_constructor_construct_yaml_float
    ),
    code!(
        "ruamel.yaml.constructor:RoundTripConstructor.construct_yaml_str",
        round_trip_constructor_construct_yaml_str
    ),
    code!(
        "ruamel.yaml.constructor:RoundTripConstructor.construct_rt_sequence",
        round_trip_constructor_construct_rt_sequence
    ),
    code!(
        "ruamel.yaml.constructor:RoundTripConstructor.flatten_mapping",
        round_trip_constructor_flatten_mapping
    ),
    code!(
        "ruamel.yaml.constructor:RoundTripConstructor._sentinel",
        round_trip_constructor_sentinel
    ),
    code!(
        "ruamel.yaml.constructor:RoundTripConstructor.construct_mapping",
        round_trip_constructor_construct_mapping
    ),
    code!(
        "ruamel.yaml.constructor:RoundTripConstructor.construct_setting",
        round_trip_constructor_construct_setting
    ),
    code!(
        "ruamel.yaml.constructor:RoundTripConstructor.construct_yaml_seq",
        round_trip_constructor_construct_yaml_seq
    ),
    code!(
        "ruamel.yaml.constructor:RoundTripConstructor.construct_yaml_map",
        round_trip_constructor_construct_yaml_map
    ),
    code!(
        "ruamel.yaml.constructor:RoundTripConstructor.set_collection_style",
        round_trip_constructor_set_collection_style
    ),
    code!(
        "ruamel.yaml.constructor:RoundTripConstructor.construct_yaml_object",
        round_trip_constructor_construct_yaml_object
    ),
    code!(
        "ruamel.yaml.constructor:RoundTripConstructor.construct_yaml_omap",
        round_trip_constructor_construct_yaml_omap
    ),
    code!(
        "ruamel.yaml.constructor:RoundTripConstructor.construct_yaml_set",
        round_trip_constructor_construct_yaml_set
    ),
    code!(
        "ruamel.yaml.constructor:RoundTripConstructor.construct_unknown",
        round_trip_constructor_construct_unknown
    ),
    code!(
        "ruamel.yaml.constructor:RoundTripConstructor.construct_yaml_timestamp",
        round_trip_constructor_construct_yaml_timestamp
    ),
    code!(
        "ruamel.yaml.constructor:RoundTripConstructor.construct_yaml_sbool",
        round_trip_constructor_construct_yaml_sbool
    ),
];
