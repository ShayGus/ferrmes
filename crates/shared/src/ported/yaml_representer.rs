//! `ruamel.yaml.representer` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `ruamel.yaml.representer:BaseRepresenter.__init__`
fn base_representer_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let default_style = locals.take("default_style");
        let default_flow_style = locals.take("default_flow_style");
        let dumper = locals.take("dumper");
        world.set(&this, "dumper", dumper.clone()).await?;
        if !world.get(&this, "dumper").await?.is_none() {
            let new_1 = this.clone();
            world
                .set(&world.get(&this, "dumper").await?, "_representer", new_1)
                .await?;
        }
        world
            .set(&this, "default_style", default_style.clone())
            .await?;
        world
            .set(&this, "default_flow_style", default_flow_style.clone())
            .await?;
        world
            .set(&this, "represented_objects", NewDict::default().done())
            .await?;
        world.set(&this, "object_keeper", list(vec![])).await?;
        world.set(&this, "alias_key", Val::None).await?;
        world
            .set(&this, "sort_base_mapping_type_on_output", Val::Bool(true))
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.representer:BaseRepresenter.serializer`
fn base_representer_serializer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut done_1 = block(async {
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
                return Ok(Flow::Return(world.get(&this, "dumper.serializer").await?));
            }
            return Ok(Flow::Return(world.get(&this, "dumper._serializer").await?));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(this.clone()));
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

/// `ruamel.yaml.representer:BaseRepresenter.represent`
fn base_representer_represent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        let node = world
            .call(&this, "represent_data", Args::new([data.clone()]))
            .await?;
        world
            .call(
                &world.get(&this, "serializer").await?,
                "serialize",
                Args::new([node.clone()]),
            )
            .await?;
        world
            .set(&this, "represented_objects", NewDict::default().done())
            .await?;
        world.set(&this, "object_keeper", list(vec![])).await?;
        world.set(&this, "alias_key", Val::None).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.representer:BaseRepresenter.represent_data`
fn base_representer_represent_data(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        if world
            .is_true(
                &world
                    .call(&this, "ignore_aliases", Args::new([data.clone()]))
                    .await?,
            )
            .await?
        {
            world.set(&this, "alias_key", Val::None).await?;
        } else {
            world
                .set(
                    &this,
                    "alias_key",
                    call(world, "builtins:id", Args::new([data.clone()])).await?,
                )
                .await?;
        }
        let mut node = Val::None;
        if !world.get(&this, "alias_key").await?.is_none() {
            if contains(
                world,
                &world.get(&this, "represented_objects").await?,
                &world.get(&this, "alias_key").await?,
            )
            .await?
            {
                node = item(
                    world,
                    &world.get(&this, "represented_objects").await?,
                    &world.get(&this, "alias_key").await?,
                )
                .await?;
                return Ok(node.clone());
            }
            world
                .call(
                    &world.get(&this, "object_keeper").await?,
                    "append",
                    Args::new([data.clone()]),
                )
                .await?;
        }
        let data_types = world
            .get(
                &call(world, "builtins:type", Args::new([data.clone()])).await?,
                "__mro__",
            )
            .await?;
        if contains(
            world,
            &world.get(&this, "yaml_representers").await?,
            &item(world, &data_types, &Val::Int(0)).await?,
        )
        .await?
        {
            node = world
                .call(
                    &item(
                        world,
                        &world.get(&this, "yaml_representers").await?,
                        &item(world, &data_types, &Val::Int(0)).await?,
                    )
                    .await?,
                    "__call__",
                    Args::new([this.clone(), data.clone()]),
                )
                .await?;
        } else {
            let mut each_1 = Each::of(world, &data_types).await?;
            let is_ended_4 = 'whole_3: {
                while let Some(thing_2) = each_1.next(world).await? {
                    let data_type = thing_2;
                    if contains(
                        world,
                        &world.get(&this, "yaml_multi_representers").await?,
                        &data_type,
                    )
                    .await?
                    {
                        node = world
                            .call(
                                &item(
                                    world,
                                    &world.get(&this, "yaml_multi_representers").await?,
                                    &data_type,
                                )
                                .await?,
                                "__call__",
                                Args::new([this.clone(), data.clone()]),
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
                    &world.get(&this, "yaml_multi_representers").await?,
                    &Val::None,
                )
                .await?
                {
                    node = world
                        .call(
                            &item(
                                world,
                                &world.get(&this, "yaml_multi_representers").await?,
                                &Val::None,
                            )
                            .await?,
                            "__call__",
                            Args::new([this.clone(), data.clone()]),
                        )
                        .await?;
                } else if contains(
                    world,
                    &world.get(&this, "yaml_representers").await?,
                    &Val::None,
                )
                .await?
                {
                    node = world
                        .call(
                            &item(
                                world,
                                &world.get(&this, "yaml_representers").await?,
                                &Val::None,
                            )
                            .await?,
                            "__call__",
                            Args::new([this.clone(), data.clone()]),
                        )
                        .await?;
                } else {
                    node = call(
                        world,
                        "ruamel.yaml.representer:ScalarNode",
                        Args::new([
                            Val::None,
                            call(world, "builtins:str", Args::new([data.clone()])).await?,
                        ]),
                    )
                    .await?;
                }
            }
        }
        Ok(node.clone())
    })
}

/// `ruamel.yaml.representer:BaseRepresenter.represent_key`
fn base_representer_represent_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        world
            .call(&this, "represent_data", Args::new([data.clone()]))
            .await
    })
}

/// `ruamel.yaml.representer:BaseRepresenter.add_representer`
fn base_representer_add_representer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let data_type = locals.take("data_type");
        let representer = locals.take("representer");
        if !contains(
            world,
            &world.get(&cls, "__dict__").await?,
            &text("yaml_representers"),
        )
        .await?
        {
            world
                .set(
                    &cls,
                    "yaml_representers",
                    world
                        .call(
                            &world.get(&cls, "yaml_representers").await?,
                            "copy",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
        }
        let new_1 = representer.clone();
        put_item(
            world,
            &world.get(&cls, "yaml_representers").await?,
            &data_type,
            new_1,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.representer:BaseRepresenter.add_multi_representer`
fn base_representer_add_multi_representer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let data_type = locals.take("data_type");
        let representer = locals.take("representer");
        if !contains(
            world,
            &world.get(&cls, "__dict__").await?,
            &text("yaml_multi_representers"),
        )
        .await?
        {
            world
                .set(
                    &cls,
                    "yaml_multi_representers",
                    world
                        .call(
                            &world.get(&cls, "yaml_multi_representers").await?,
                            "copy",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
        }
        let new_1 = representer.clone();
        put_item(
            world,
            &world.get(&cls, "yaml_multi_representers").await?,
            &data_type,
            new_1,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.representer:BaseRepresenter.represent_scalar`
fn base_representer_represent_scalar(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut tag = locals.take("tag");
        let value = locals.take("value");
        let mut style = locals.take("style");
        let anchor = locals.take("anchor");
        if style.is_none() {
            style = world.get(&this, "default_style").await?;
        }
        let mut comment = Val::None;
        if world.is_true(&style).await?
            && (contains(
                world,
                &text("|>"),
                &item(world, &style, &Val::Int(0)).await?,
            )
            .await?)
        {
            comment = call(
                world,
                "builtins:getattr",
                Args::new([value.clone(), text("comment"), Val::None]),
            )
            .await?;
            if world.is_true(&comment).await? {
                comment = list(vec![Val::None, list(vec![comment.clone()])]);
            }
        }
        if world
            .is_instance(&tag, &world.name("builtins:str")?)
            .await?
        {
            tag = call(
                world,
                "ruamel.yaml.representer:Tag",
                Args::default().with("suffix", tag.clone()),
            )
            .await?;
        }
        let node = call(
            world,
            "ruamel.yaml.representer:ScalarNode",
            Args::new([tag.clone(), value.clone()])
                .with("style", style.clone())
                .with("comment", comment.clone())
                .with("anchor", anchor.clone()),
        )
        .await?;
        if !world.get(&this, "alias_key").await?.is_none() {
            let new_1 = node.clone();
            put_item(
                world,
                &world.get(&this, "represented_objects").await?,
                &world.get(&this, "alias_key").await?,
                new_1,
            )
            .await?;
        }
        Ok(node.clone())
    })
}

/// `ruamel.yaml.representer:BaseRepresenter.represent_sequence`
fn base_representer_represent_sequence(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut tag = locals.take("tag");
        let sequence = locals.take("sequence");
        let flow_style = locals.take("flow_style");
        let value = list(vec![]);
        if world
            .is_instance(&tag, &world.name("builtins:str")?)
            .await?
        {
            tag = call(
                world,
                "ruamel.yaml.representer:Tag",
                Args::default().with("suffix", tag.clone()),
            )
            .await?;
        }
        let node = call(
            world,
            "ruamel.yaml.representer:SequenceNode",
            Args::new([tag.clone(), value.clone()]).with("flow_style", flow_style.clone()),
        )
        .await?;
        if !world.get(&this, "alias_key").await?.is_none() {
            let new_1 = node.clone();
            put_item(
                world,
                &world.get(&this, "represented_objects").await?,
                &world.get(&this, "alias_key").await?,
                new_1,
            )
            .await?;
        }
        let mut best_style = Val::Bool(true);
        let mut each_2 = Each::of(world, &sequence).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let item_ = thing_3;
            let node_item = world
                .call(&this, "represent_data", Args::new([item_.clone()]))
                .await?;
            if !(world
                .is_instance(
                    &node_item,
                    &world.look_up("ruamel.yaml.representer:ScalarNode").await?,
                )
                .await?
                && !(world
                    .is_true(&world.get(&node_item, "style").await?)
                    .await?))
            {
                best_style = Val::Bool(false);
            }
            world
                .call(&value, "append", Args::new([node_item.clone()]))
                .await?;
        }
        if flow_style.is_none() {
            if !world.get(&this, "default_flow_style").await?.is_none() {
                world
                    .set(
                        &node,
                        "flow_style",
                        world.get(&this, "default_flow_style").await?,
                    )
                    .await?;
            } else {
                world.set(&node, "flow_style", best_style.clone()).await?;
            }
        }
        Ok(node.clone())
    })
}

/// `ruamel.yaml.representer:BaseRepresenter.represent_omap`
fn base_representer_represent_omap(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut tag = locals.take("tag");
        let omap = locals.take("omap");
        let flow_style = locals.take("flow_style");
        let value = list(vec![]);
        if world
            .is_instance(&tag, &world.name("builtins:str")?)
            .await?
        {
            tag = call(
                world,
                "ruamel.yaml.representer:Tag",
                Args::default().with("suffix", tag.clone()),
            )
            .await?;
        }
        let node = call(
            world,
            "ruamel.yaml.representer:SequenceNode",
            Args::new([tag.clone(), value.clone()]).with("flow_style", flow_style.clone()),
        )
        .await?;
        if !world.get(&this, "alias_key").await?.is_none() {
            let new_1 = node.clone();
            put_item(
                world,
                &world.get(&this, "represented_objects").await?,
                &world.get(&this, "alias_key").await?,
                new_1,
            )
            .await?;
        }
        let best_style = Val::Bool(true);
        let mut each_2 = Each::of(world, &omap).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let item_key = thing_3;
            let item_val = item(world, &omap, &item_key).await?;
            let node_item = world
                .call(
                    &this,
                    "represent_data",
                    Args::new([{
                        let new_4 = NewDict::default();
                        new_4.put(item_key.clone(), item_val.clone());
                        new_4.done()
                    }]),
                )
                .await?;
            world
                .call(&value, "append", Args::new([node_item.clone()]))
                .await?;
        }
        if flow_style.is_none() {
            if !world.get(&this, "default_flow_style").await?.is_none() {
                world
                    .set(
                        &node,
                        "flow_style",
                        world.get(&this, "default_flow_style").await?,
                    )
                    .await?;
            } else {
                world.set(&node, "flow_style", best_style.clone()).await?;
            }
        }
        Ok(node.clone())
    })
}

/// `ruamel.yaml.representer:BaseRepresenter.represent_mapping`
fn base_representer_represent_mapping(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut tag = locals.take("tag");
        let mut mapping = locals.take("mapping");
        let flow_style = locals.take("flow_style");
        let value = list(vec![]);
        if world
            .is_instance(&tag, &world.name("builtins:str")?)
            .await?
        {
            tag = call(
                world,
                "ruamel.yaml.representer:Tag",
                Args::default().with("suffix", tag.clone()),
            )
            .await?;
        }
        let node = call(
            world,
            "ruamel.yaml.representer:MappingNode",
            Args::new([tag.clone(), value.clone()]).with("flow_style", flow_style.clone()),
        )
        .await?;
        if !world.get(&this, "alias_key").await?.is_none() {
            let new_1 = node.clone();
            put_item(
                world,
                &world.get(&this, "represented_objects").await?,
                &world.get(&this, "alias_key").await?,
                new_1,
            )
            .await?;
        }
        let mut best_style = Val::Bool(true);
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([mapping.clone(), text("items")]),
                )
                .await?,
            )
            .await?
        {
            mapping = call(
                world,
                "builtins:list",
                Args::new([world.call(&mapping, "items", Args::default()).await?]),
            )
            .await?;
            if world
                .is_true(&world.get(&this, "sort_base_mapping_type_on_output").await?)
                .await?
            {
                let mut done_2 = block(async {
                    mapping = call(world, "builtins:sorted", Args::new([mapping.clone()])).await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_3) = &done_2 {
                    let error_3 = error_3.clone();
                    if takes(world, &error_3, &world.name("builtins:TypeError")?).await? {
                        done_2 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                done_2?;
            }
        }
        let mut each_4 = Each::of(world, &mapping).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let [part_6, part_7] = unpack(world, &thing_5).await?;
            let item_key = part_6;
            let item_value = part_7;
            let node_key = world
                .call(&this, "represent_key", Args::new([item_key.clone()]))
                .await?;
            let node_value = world
                .call(&this, "represent_data", Args::new([item_value.clone()]))
                .await?;
            if !(world
                .is_instance(
                    &node_key,
                    &world.look_up("ruamel.yaml.representer:ScalarNode").await?,
                )
                .await?
                && !(world.is_true(&world.get(&node_key, "style").await?).await?))
            {
                best_style = Val::Bool(false);
            }
            if !(world
                .is_instance(
                    &node_value,
                    &world.look_up("ruamel.yaml.representer:ScalarNode").await?,
                )
                .await?
                && !(world
                    .is_true(&world.get(&node_value, "style").await?)
                    .await?))
            {
                best_style = Val::Bool(false);
            }
            world
                .call(
                    &value,
                    "append",
                    Args::new([Val::tuple([node_key.clone(), node_value.clone()])]),
                )
                .await?;
        }
        if flow_style.is_none() {
            if !world.get(&this, "default_flow_style").await?.is_none() {
                world
                    .set(
                        &node,
                        "flow_style",
                        world.get(&this, "default_flow_style").await?,
                    )
                    .await?;
            } else {
                world.set(&node, "flow_style", best_style.clone()).await?;
            }
        }
        Ok(node.clone())
    })
}

/// `ruamel.yaml.representer:BaseRepresenter.ignore_aliases`
fn base_representer_ignore_aliases(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(false)) })
}

/// `ruamel.yaml.representer:SafeRepresenter.ignore_aliases`
fn safe_representer_ignore_aliases(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        if data.is_none()
            || (world
                .is_instance(&data, &world.name("builtins:tuple")?)
                .await?
                && (equal(world, &data, &Val::tuple([])).await?))
        {
            return Ok(Val::Bool(true));
        }
        if world
            .is_instance(
                &data,
                &Val::tuple([
                    world.name("builtins:bytes")?,
                    world.name("builtins:str")?,
                    world.name("builtins:bool")?,
                    world.name("builtins:int")?,
                    world.name("builtins:float")?,
                ]),
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool(false))
    })
}

/// `ruamel.yaml.representer:SafeRepresenter.represent_none`
fn safe_representer_represent_none(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "represent_scalar",
                Args::new([text("tag:yaml.org,2002:null"), text("null")]),
            )
            .await
    })
}

/// `ruamel.yaml.representer:SafeRepresenter.represent_str`
fn safe_representer_represent_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        world
            .call(
                &this,
                "represent_scalar",
                Args::new([text("tag:yaml.org,2002:str"), data.clone()]),
            )
            .await
    })
}

/// `ruamel.yaml.representer:SafeRepresenter.represent_binary`
fn safe_representer_represent_binary(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut data = locals.take("data");
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([world.look_up("base64").await?, text("encodebytes")]),
                )
                .await?,
            )
            .await?
        {
            data = world
                .call(
                    &call(world, "base64:encodebytes", Args::new([data.clone()])).await?,
                    "decode",
                    Args::new([text("ascii")]),
                )
                .await?;
        } else {
            data = world
                .call(
                    &world
                        .call(
                            &world.look_up("base64").await?,
                            "encodestring",
                            Args::new([data.clone()]),
                        )
                        .await?,
                    "decode",
                    Args::new([text("ascii")]),
                )
                .await?;
        }
        world
            .call(
                &this,
                "represent_scalar",
                Args::new([text("tag:yaml.org,2002:binary"), data.clone()])
                    .with("style", text("|")),
            )
            .await
    })
}

/// `ruamel.yaml.representer:SafeRepresenter.represent_bool`
fn safe_representer_represent_bool(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        let anchor = locals.take("anchor");
        let mut value = Val::None;
        let mut done_1 = block(async {
            value = item(
                world,
                &world.get(&this, "dumper.boolean_representation").await?,
                &call(world, "builtins:bool", Args::new([data.clone()])).await?,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async {
                    if world.is_true(&data).await? {
                        value = text("true");
                    } else {
                        value = text("false");
                    }
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        world
            .call(
                &this,
                "represent_scalar",
                Args::new([text("tag:yaml.org,2002:bool"), value.clone()])
                    .with("anchor", anchor.clone()),
            )
            .await
    })
}

/// `ruamel.yaml.representer:SafeRepresenter.represent_int`
fn safe_representer_represent_int(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        world
            .call(
                &this,
                "represent_scalar",
                Args::new([
                    text("tag:yaml.org,2002:int"),
                    call(world, "builtins:str", Args::new([data.clone()])).await?,
                ]),
            )
            .await
    })
}

/// `ruamel.yaml.representer:SafeRepresenter.represent_float`
fn safe_representer_represent_float(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        let mut value = Val::None;
        if (!equal(world, &data, &data).await?)
            || ((equal(world, &data, &Val::Float(0.0)).await?)
                && (equal(world, &data, &Val::Float(1.0)).await?))
        {
            value = text(".nan");
        } else if equal(world, &data, &world.get(&this, "inf_value").await?).await? {
            value = text(".inf");
        } else if equal(
            world,
            &data,
            &negative(world, &world.get(&this, "inf_value").await?).await?,
        )
        .await?
        {
            value = text("-.inf");
        } else {
            value = world
                .call(
                    &call(world, "builtins:repr", Args::new([data.clone()])).await?,
                    "lower",
                    Args::default(),
                )
                .await?;
            if equal(
                world,
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        world.get(&this, "serializer").await?,
                        text("use_version"),
                        Val::None,
                    ]),
                )
                .await?,
                &Val::tuple([Val::Int(1), Val::Int(1)]),
            )
            .await?
            {
                if (!contains(world, &value, &text(".")).await?)
                    && (contains(world, &value, &text("e")).await?)
                {
                    value = world
                        .call(
                            &value,
                            "replace",
                            Args::new([text("e"), text(".0e"), Val::Int(1)]),
                        )
                        .await?;
                }
            }
        }
        world
            .call(
                &this,
                "represent_scalar",
                Args::new([text("tag:yaml.org,2002:float"), value.clone()]),
            )
            .await
    })
}

/// `ruamel.yaml.representer:SafeRepresenter.represent_list`
fn safe_representer_represent_list(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        world
            .call(
                &this,
                "represent_sequence",
                Args::new([text("tag:yaml.org,2002:seq"), data.clone()]),
            )
            .await
    })
}

/// `ruamel.yaml.representer:SafeRepresenter.represent_dict`
fn safe_representer_represent_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        world
            .call(
                &this,
                "represent_mapping",
                Args::new([text("tag:yaml.org,2002:map"), data.clone()]),
            )
            .await
    })
}

/// `ruamel.yaml.representer:SafeRepresenter.represent_ordereddict`
fn safe_representer_represent_ordereddict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        world
            .call(
                &this,
                "represent_omap",
                Args::new([text("tag:yaml.org,2002:omap"), data.clone()]),
            )
            .await
    })
}

/// `ruamel.yaml.representer:SafeRepresenter.represent_set`
fn safe_representer_represent_set(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        let value = NewDict::default().done();
        let mut each_1 = Each::of(world, &data).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let key = thing_2;
            put_item(world, &value, &key, Val::None).await?;
        }
        world
            .call(
                &this,
                "represent_mapping",
                Args::new([text("tag:yaml.org,2002:set"), value.clone()]),
            )
            .await
    })
}

/// `ruamel.yaml.representer:SafeRepresenter.represent_date`
fn safe_representer_represent_date(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        let value = world.call(&data, "isoformat", Args::default()).await?;
        world
            .call(
                &this,
                "represent_scalar",
                Args::new([text("tag:yaml.org,2002:timestamp"), value.clone()]),
            )
            .await
    })
}

/// `ruamel.yaml.representer:SafeRepresenter.represent_datetime`
fn safe_representer_represent_datetime(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        let value = world
            .call(&data, "isoformat", Args::new([text(" ")]))
            .await?;
        world
            .call(
                &this,
                "represent_scalar",
                Args::new([text("tag:yaml.org,2002:timestamp"), value.clone()]),
            )
            .await
    })
}

/// `ruamel.yaml.representer:SafeRepresenter.represent_yaml_object`
fn safe_representer_represent_yaml_object(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let tag = locals.take("tag");
        let data = locals.take("data");
        let flow_style = locals.take("flow_style");
        let mut state = Val::None;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([data.clone(), text("__getstate__")]),
                )
                .await?,
            )
            .await?
        {
            state = world.call(&data, "__getstate__", Args::default()).await?;
        } else {
            state = world
                .call(
                    &world.get(&data, "__dict__").await?,
                    "copy",
                    Args::default(),
                )
                .await?;
        }
        world
            .call(
                &this,
                "represent_mapping",
                Args::new([tag.clone(), state.clone()]).with("flow_style", flow_style.clone()),
            )
            .await
    })
}

/// `ruamel.yaml.representer:SafeRepresenter.represent_undefined`
fn safe_representer_represent_undefined(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        return Err(raised(
            world,
            &call(
                world,
                "ruamel.yaml.representer:RepresenterError",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("cannot represent an object: ");
                    shown_1 += &shown(world, &data, 's', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?,
        )
        .await);
    })
}

/// `ruamel.yaml.representer:Representer.represent_complex`
fn representer_represent_complex(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut data = locals.take("data");
        if equal(world, &world.get(&data, "imag").await?, &Val::Float(0.0)).await? {
            data = call(
                world,
                "builtins:repr",
                Args::new([world.get(&data, "real").await?]),
            )
            .await?;
        } else if equal(world, &world.get(&data, "real").await?, &Val::Float(0.0)).await? {
            data = {
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &world.get(&data, "imag").await?, 'r', "").await?;
                shown_1.push_str("j");
                Val::from(shown_1)
            };
        } else if ordered(
            world,
            &world.get(&data, "imag").await?,
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            data = {
                let mut shown_2 = String::new();
                shown_2 += &shown(world, &world.get(&data, "real").await?, 'r', "").await?;
                shown_2.push_str("+");
                shown_2 += &shown(world, &world.get(&data, "imag").await?, 'r', "").await?;
                shown_2.push_str("j");
                Val::from(shown_2)
            };
        } else {
            data = {
                let mut shown_3 = String::new();
                shown_3 += &shown(world, &world.get(&data, "real").await?, 'r', "").await?;
                shown_3 += &shown(world, &world.get(&data, "imag").await?, 'r', "").await?;
                shown_3.push_str("j");
                Val::from(shown_3)
            };
        }
        world
            .call(
                &this,
                "represent_scalar",
                Args::new([text("tag:yaml.org,2002:python/complex"), data.clone()]),
            )
            .await
    })
}

/// `ruamel.yaml.representer:Representer.represent_tuple`
fn representer_represent_tuple(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        world
            .call(
                &this,
                "represent_sequence",
                Args::new([text("tag:yaml.org,2002:python/tuple"), data.clone()]),
            )
            .await
    })
}

/// `ruamel.yaml.representer:Representer.represent_name`
fn representer_represent_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        let mut name = Val::None;
        let mut done_1 = block(async {
            name = {
                let mut shown_2 = String::new();
                shown_2 += &shown(world, &world.get(&data, "__module__").await?, 's', "").await?;
                shown_2.push_str(".");
                shown_2 += &shown(world, &world.get(&data, "__qualname__").await?, 's', "").await?;
                Val::from(shown_2)
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async {
                    name = {
                        let mut shown_4 = String::new();
                        shown_4 +=
                            &shown(world, &world.get(&data, "__module__").await?, 's', "").await?;
                        shown_4.push_str(".");
                        shown_4 +=
                            &shown(world, &world.get(&data, "__name__").await?, 's', "").await?;
                        Val::from(shown_4)
                    };
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        world
            .call(
                &this,
                "represent_scalar",
                Args::new([
                    op(
                        world,
                        Op::Add,
                        &text("tag:yaml.org,2002:python/name:"),
                        &name,
                    )
                    .await?,
                    text(""),
                ]),
            )
            .await
    })
}

/// `ruamel.yaml.representer:Representer.represent_module`
fn representer_represent_module(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        world
            .call(
                &this,
                "represent_scalar",
                Args::new([
                    op(
                        world,
                        Op::Add,
                        &text("tag:yaml.org,2002:python/module:"),
                        &world.get(&data, "__name__").await?,
                    )
                    .await?,
                    text(""),
                ]),
            )
            .await
    })
}

/// `ruamel.yaml.representer:Representer.represent_object`
fn representer_represent_object(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        let cls = call(world, "builtins:type", Args::new([data.clone()])).await?;
        let mut reduce = Val::None;
        if contains(world, &world.look_up("copyreg:dispatch_table").await?, &cls).await? {
            reduce = world
                .call(
                    &item(world, &world.look_up("copyreg:dispatch_table").await?, &cls).await?,
                    "__call__",
                    Args::new([data.clone()]),
                )
                .await?;
        } else if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([data.clone(), text("__reduce_ex__")]),
                )
                .await?,
            )
            .await?
        {
            reduce = world
                .call(&data, "__reduce_ex__", Args::new([Val::Int(2)]))
                .await?;
        } else if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([data.clone(), text("__reduce__")]),
                )
                .await?,
            )
            .await?
        {
            reduce = world.call(&data, "__reduce__", Args::default()).await?;
        } else {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.representer:RepresenterError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("cannot represent object: ");
                        shown_1 += &shown(world, &data, 'r', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        reduce = item(
            world,
            &op(
                world,
                Op::Add,
                &call(world, "builtins:list", Args::new([reduce.clone()])).await?,
                &op(world, Op::Mul, &list(vec![Val::None]), &Val::Int(5)).await?,
            )
            .await?,
            &slice(world, Val::None, Val::Int(5), Val::None).await?,
        )
        .await?;
        let [part_2, part_3, part_4, part_5, part_6] = unpack(world, &reduce).await?;
        let mut function = part_2;
        let mut args_ = part_3;
        let mut state = part_4;
        let mut listitems = part_5;
        let mut dictitems = part_6;
        args_ = call(world, "builtins:list", Args::new([args_.clone()])).await?;
        if state.is_none() {
            state = NewDict::default().done();
        }
        if !listitems.is_none() {
            listitems = call(world, "builtins:list", Args::new([listitems.clone()])).await?;
        }
        if !dictitems.is_none() {
            dictitems = call(world, "builtins:dict", Args::new([dictitems.clone()])).await?;
        }
        let mut tag = Val::None;
        let mut newobj = Val::None;
        if equal(
            world,
            &world.get(&function, "__name__").await?,
            &text("__newobj__"),
        )
        .await?
        {
            function = item(world, &args_, &Val::Int(0)).await?;
            args_ = item(
                world,
                &args_,
                &slice(world, Val::Int(1), Val::None, Val::None).await?,
            )
            .await?;
            tag = text("tag:yaml.org,2002:python/object/new:");
            newobj = Val::Bool(true);
        } else {
            tag = text("tag:yaml.org,2002:python/object/apply:");
            newobj = Val::Bool(false);
        }
        let mut function_name = Val::None;
        let mut done_7 = block(async {
            function_name = {
                let mut shown_8 = String::new();
                shown_8 +=
                    &shown(world, &world.get(&function, "__module__").await?, 's', "").await?;
                shown_8.push_str(".");
                shown_8 +=
                    &shown(world, &world.get(&function, "__qualname__").await?, 's', "").await?;
                Val::from(shown_8)
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_9) = &done_7 {
            let error_9 = error_9.clone();
            if takes(world, &error_9, &world.name("builtins:AttributeError")?).await? {
                done_7 = block(async {
                    function_name = {
                        let mut shown_10 = String::new();
                        shown_10 +=
                            &shown(world, &world.get(&function, "__module__").await?, 's', "")
                                .await?;
                        shown_10.push_str(".");
                        shown_10 +=
                            &shown(world, &world.get(&function, "__name__").await?, 's', "")
                                .await?;
                        Val::from(shown_10)
                    };
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_7?;
        if !world.is_true(&args_).await?
            && !world.is_true(&listitems).await?
            && !world.is_true(&dictitems).await?
            && world
                .is_instance(&state, &world.name("builtins:dict")?)
                .await?
            && world.is_true(&newobj).await?
        {
            return world
                .call(
                    &this,
                    "represent_mapping",
                    Args::new([
                        op(
                            world,
                            Op::Add,
                            &text("tag:yaml.org,2002:python/object:"),
                            &function_name,
                        )
                        .await?,
                        state.clone(),
                    ]),
                )
                .await;
        }
        if !world.is_true(&listitems).await?
            && !world.is_true(&dictitems).await?
            && world
                .is_instance(&state, &world.name("builtins:dict")?)
                .await?
            && !world.is_true(&state).await?
        {
            return world
                .call(
                    &this,
                    "represent_sequence",
                    Args::new([
                        op(world, Op::Add, &tag, &function_name).await?,
                        args_.clone(),
                    ]),
                )
                .await;
        }
        let value = NewDict::default().done();
        if world.is_true(&args_).await? {
            put_item(world, &value, &text("args"), args_.clone()).await?;
        }
        if world.is_true(&state).await?
            || !(world
                .is_instance(&state, &world.name("builtins:dict")?)
                .await?)
        {
            put_item(world, &value, &text("state"), state.clone()).await?;
        }
        if world.is_true(&listitems).await? {
            put_item(world, &value, &text("listitems"), listitems.clone()).await?;
        }
        if world.is_true(&dictitems).await? {
            put_item(world, &value, &text("dictitems"), dictitems.clone()).await?;
        }
        world
            .call(
                &this,
                "represent_mapping",
                Args::new([
                    op(world, Op::Add, &tag, &function_name).await?,
                    value.clone(),
                ]),
            )
            .await
    })
}

/// `ruamel.yaml.representer:RoundTripRepresenter.__init__`
fn round_trip_representer_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let default_style = locals.take("default_style");
        let mut default_flow_style = locals.take("default_flow_style");
        let dumper = locals.take("dumper");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([dumper.clone(), text("typ")]),
                )
                .await?,
            )
            .await?)
            && default_flow_style.is_none()
        {
            default_flow_style = Val::Bool(false);
        }
        world
            .call(
                &world
                    .look_up("ruamel.yaml.representer:SafeRepresenter")
                    .await?,
                "__init__",
                Args::new([this.clone()])
                    .with("default_style", default_style.clone())
                    .with("default_flow_style", default_flow_style.clone())
                    .with("dumper", dumper.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.representer:RoundTripRepresenter.ignore_aliases`
fn round_trip_representer_ignore_aliases(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        let mut done_1 = block(async {
            if (!world.get(&data, "anchor").await?.is_none())
                && (!world.get(&data, "anchor.value").await?.is_none())
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        world
            .call(
                &world
                    .look_up("ruamel.yaml.representer:SafeRepresenter")
                    .await?,
                "ignore_aliases",
                Args::new([this.clone(), data.clone()]),
            )
            .await
    })
}

/// `ruamel.yaml.representer:RoundTripRepresenter.represent_none`
fn round_trip_representer_represent_none(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if (equal(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "represented_objects").await?]),
            )
            .await?,
            &Val::Int(0),
        )
        .await?)
            && !(world
                .is_true(&world.get(&this, "serializer.use_explicit_start").await?)
                .await?)
        {
            return world
                .call(
                    &this,
                    "represent_scalar",
                    Args::new([text("tag:yaml.org,2002:null"), text("null")]),
                )
                .await;
        }
        world
            .call(
                &this,
                "represent_scalar",
                Args::new([text("tag:yaml.org,2002:null"), text("")]),
            )
            .await
    })
}

/// `ruamel.yaml.representer:RoundTripRepresenter.represent_literal_scalarstring`
fn round_trip_representer_represent_literal_scalarstring(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        let mut tag = Val::None;
        let style = text("|");
        let anchor = world
            .call(
                &data,
                "yaml_anchor",
                Args::default().with("any", Val::Bool(true)),
            )
            .await?;
        tag = text("tag:yaml.org,2002:str");
        world
            .call(
                &this,
                "represent_scalar",
                Args::new([tag.clone(), data.clone()])
                    .with("style", style.clone())
                    .with("anchor", anchor.clone()),
            )
            .await
    })
}

/// `ruamel.yaml.representer:RoundTripRepresenter.represent_folded_scalarstring`
fn round_trip_representer_represent_folded_scalarstring(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut data = locals.take("data");
        let mut tag = Val::None;
        let style = text(">");
        let anchor = world
            .call(
                &data,
                "yaml_anchor",
                Args::default().with("any", Val::Bool(true)),
            )
            .await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:reversed",
                Args::new([call(
                    world,
                    "builtins:getattr",
                    Args::new([data.clone(), text("fold_pos"), list(vec![])]),
                )
                .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let fold_pos = thing_2;
            if (equal(world, &item(world, &data, &fold_pos).await?, &text(" ")).await?)
                && ((ordered(world, &fold_pos, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
                    && !(world
                        .is_true(
                            &world
                                .call(
                                    &item(
                                        world,
                                        &data,
                                        &op(world, Op::Sub, &fold_pos, &Val::Int(1)).await?,
                                    )
                                    .await?,
                                    "isspace",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?))
                && ((ordered(
                    world,
                    &fold_pos,
                    &call(world, "builtins:len", Args::new([data.clone()])).await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
                    && !(world
                        .is_true(
                            &world
                                .call(
                                    &item(
                                        world,
                                        &data,
                                        &op(world, Op::Add, &fold_pos, &Val::Int(1)).await?,
                                    )
                                    .await?,
                                    "isspace",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?))
            {
                data = op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &item(
                            world,
                            &data,
                            &slice(world, Val::None, fold_pos.clone(), Val::None).await?,
                        )
                        .await?,
                        &text("\u{7}"),
                    )
                    .await?,
                    &item(
                        world,
                        &data,
                        &slice(world, fold_pos.clone(), Val::None, Val::None).await?,
                    )
                    .await?,
                )
                .await?;
            }
        }
        tag = text("tag:yaml.org,2002:str");
        world
            .call(
                &this,
                "represent_scalar",
                Args::new([tag.clone(), data.clone()])
                    .with("style", style.clone())
                    .with("anchor", anchor.clone()),
            )
            .await
    })
}

/// `ruamel.yaml.representer:RoundTripRepresenter.represent_single_quoted_scalarstring`
fn round_trip_representer_represent_single_quoted_scalarstring(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        let mut tag = Val::None;
        let style = text("'");
        let anchor = world
            .call(
                &data,
                "yaml_anchor",
                Args::default().with("any", Val::Bool(true)),
            )
            .await?;
        tag = text("tag:yaml.org,2002:str");
        world
            .call(
                &this,
                "represent_scalar",
                Args::new([tag.clone(), data.clone()])
                    .with("style", style.clone())
                    .with("anchor", anchor.clone()),
            )
            .await
    })
}

/// `ruamel.yaml.representer:RoundTripRepresenter.represent_double_quoted_scalarstring`
fn round_trip_representer_represent_double_quoted_scalarstring(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        let mut tag = Val::None;
        let style = text("\"");
        let anchor = world
            .call(
                &data,
                "yaml_anchor",
                Args::default().with("any", Val::Bool(true)),
            )
            .await?;
        tag = text("tag:yaml.org,2002:str");
        world
            .call(
                &this,
                "represent_scalar",
                Args::new([tag.clone(), data.clone()])
                    .with("style", style.clone())
                    .with("anchor", anchor.clone()),
            )
            .await
    })
}

/// `ruamel.yaml.representer:RoundTripRepresenter.represent_plain_scalarstring`
fn round_trip_representer_represent_plain_scalarstring(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        let mut tag = Val::None;
        let style = text("");
        let anchor = world
            .call(
                &data,
                "yaml_anchor",
                Args::default().with("any", Val::Bool(true)),
            )
            .await?;
        tag = text("tag:yaml.org,2002:str");
        world
            .call(
                &this,
                "represent_scalar",
                Args::new([tag.clone(), data.clone()])
                    .with("style", style.clone())
                    .with("anchor", anchor.clone()),
            )
            .await
    })
}

/// `ruamel.yaml.representer:RoundTripRepresenter.insert_underscore`
fn round_trip_representer_insert_underscore(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let prefix = locals.take("prefix");
        let mut s = locals.take("s");
        let underscore = locals.take("underscore");
        let anchor = locals.take("anchor");
        if underscore.is_none() {
            return world
                .call(
                    &this,
                    "represent_scalar",
                    Args::new([
                        text("tag:yaml.org,2002:int"),
                        op(world, Op::Add, &prefix, &s).await?,
                    ])
                    .with("anchor", anchor.clone()),
                )
                .await;
        }
        if world
            .is_true(&item(world, &underscore, &Val::Int(0)).await?)
            .await?
        {
            let sl = call(world, "builtins:list", Args::new([s.clone()])).await?;
            let mut pos = op(
                world,
                Op::Sub,
                &call(world, "builtins:len", Args::new([s.clone()])).await?,
                &item(world, &underscore, &Val::Int(0)).await?,
            )
            .await?;
            while ordered(world, &pos, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                world
                    .call(&sl, "insert", Args::new([pos.clone(), text("_")]))
                    .await?;
                pos = change(
                    world,
                    Op::Sub,
                    &pos,
                    &item(world, &underscore, &Val::Int(0)).await?,
                )
                .await?;
            }
            s = world
                .call(&text(""), "join", Args::new([sl.clone()]))
                .await?;
        }
        if world
            .is_true(&item(world, &underscore, &Val::Int(1)).await?)
            .await?
        {
            s = op(world, Op::Add, &text("_"), &s).await?;
        }
        if world
            .is_true(&item(world, &underscore, &Val::Int(2)).await?)
            .await?
        {
            s = change(world, Op::Add, &s, &text("_")).await?;
        }
        world
            .call(
                &this,
                "represent_scalar",
                Args::new([
                    text("tag:yaml.org,2002:int"),
                    op(world, Op::Add, &prefix, &s).await?,
                ])
                .with("anchor", anchor.clone()),
            )
            .await
    })
}

/// `ruamel.yaml.representer:RoundTripRepresenter.represent_scalar_int`
fn round_trip_representer_represent_scalar_int(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        let mut s = Val::None;
        if !world.get(&data, "_width").await?.is_none() {
            s = {
                let mut shown_1 = String::new();
                shown_1 += &shown(
                    world,
                    &data,
                    ' ',
                    &{
                        let mut shown_2 = String::new();
                        shown_2.push_str("0");
                        shown_2 +=
                            &shown(world, &world.get(&data, "_width").await?, ' ', "").await?;
                        shown_2.push_str("d");
                        Val::from(shown_2)
                    }
                    .to_text(),
                )
                .await?;
                Val::from(shown_1)
            };
        } else {
            s = call(
                world,
                "builtins:format",
                Args::new([data.clone(), text("d")]),
            )
            .await?;
        }
        let anchor = world
            .call(
                &data,
                "yaml_anchor",
                Args::default().with("any", Val::Bool(true)),
            )
            .await?;
        world
            .call(
                &this,
                "insert_underscore",
                Args::new([text(""), s.clone(), world.get(&data, "_underscore").await?])
                    .with("anchor", anchor.clone()),
            )
            .await
    })
}

/// `ruamel.yaml.representer:RoundTripRepresenter.represent_binary_int`
fn round_trip_representer_represent_binary_int(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        let mut s = Val::None;
        if !world.get(&data, "_width").await?.is_none() {
            s = {
                let mut shown_1 = String::new();
                shown_1 += &shown(
                    world,
                    &data,
                    ' ',
                    &{
                        let mut shown_2 = String::new();
                        shown_2.push_str("0");
                        shown_2 +=
                            &shown(world, &world.get(&data, "_width").await?, ' ', "").await?;
                        shown_2.push_str("b");
                        Val::from(shown_2)
                    }
                    .to_text(),
                )
                .await?;
                Val::from(shown_1)
            };
        } else {
            s = call(
                world,
                "builtins:format",
                Args::new([data.clone(), text("b")]),
            )
            .await?;
        }
        let anchor = world
            .call(
                &data,
                "yaml_anchor",
                Args::default().with("any", Val::Bool(true)),
            )
            .await?;
        world
            .call(
                &this,
                "insert_underscore",
                Args::new([
                    text("0b"),
                    s.clone(),
                    world.get(&data, "_underscore").await?,
                ])
                .with("anchor", anchor.clone()),
            )
            .await
    })
}

/// `ruamel.yaml.representer:RoundTripRepresenter.represent_octal_int`
fn round_trip_representer_represent_octal_int(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        let mut s = Val::None;
        if !world.get(&data, "_width").await?.is_none() {
            s = {
                let mut shown_1 = String::new();
                shown_1 += &shown(
                    world,
                    &data,
                    ' ',
                    &{
                        let mut shown_2 = String::new();
                        shown_2.push_str("0");
                        shown_2 +=
                            &shown(world, &world.get(&data, "_width").await?, ' ', "").await?;
                        shown_2.push_str("o");
                        Val::from(shown_2)
                    }
                    .to_text(),
                )
                .await?;
                Val::from(shown_1)
            };
        } else {
            s = call(
                world,
                "builtins:format",
                Args::new([data.clone(), text("o")]),
            )
            .await?;
        }
        let anchor = world
            .call(
                &data,
                "yaml_anchor",
                Args::default().with("any", Val::Bool(true)),
            )
            .await?;
        let mut prefix = text("0o");
        if equal(
            world,
            &call(
                world,
                "builtins:getattr",
                Args::new([
                    world.get(&this, "serializer").await?,
                    text("use_version"),
                    Val::None,
                ]),
            )
            .await?,
            &Val::tuple([Val::Int(1), Val::Int(1)]),
        )
        .await?
        {
            prefix = text("0");
        }
        world
            .call(
                &this,
                "insert_underscore",
                Args::new([
                    prefix.clone(),
                    s.clone(),
                    world.get(&data, "_underscore").await?,
                ])
                .with("anchor", anchor.clone()),
            )
            .await
    })
}

/// `ruamel.yaml.representer:RoundTripRepresenter.represent_hex_int`
fn round_trip_representer_represent_hex_int(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        let mut s = Val::None;
        if !world.get(&data, "_width").await?.is_none() {
            s = {
                let mut shown_1 = String::new();
                shown_1 += &shown(
                    world,
                    &data,
                    ' ',
                    &{
                        let mut shown_2 = String::new();
                        shown_2.push_str("0");
                        shown_2 +=
                            &shown(world, &world.get(&data, "_width").await?, ' ', "").await?;
                        shown_2.push_str("x");
                        Val::from(shown_2)
                    }
                    .to_text(),
                )
                .await?;
                Val::from(shown_1)
            };
        } else {
            s = call(
                world,
                "builtins:format",
                Args::new([data.clone(), text("x")]),
            )
            .await?;
        }
        let anchor = world
            .call(
                &data,
                "yaml_anchor",
                Args::default().with("any", Val::Bool(true)),
            )
            .await?;
        world
            .call(
                &this,
                "insert_underscore",
                Args::new([
                    text("0x"),
                    s.clone(),
                    world.get(&data, "_underscore").await?,
                ])
                .with("anchor", anchor.clone()),
            )
            .await
    })
}

/// `ruamel.yaml.representer:RoundTripRepresenter.represent_hex_caps_int`
fn round_trip_representer_represent_hex_caps_int(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        let mut s = Val::None;
        if !world.get(&data, "_width").await?.is_none() {
            s = {
                let mut shown_1 = String::new();
                shown_1 += &shown(
                    world,
                    &data,
                    ' ',
                    &{
                        let mut shown_2 = String::new();
                        shown_2.push_str("0");
                        shown_2 +=
                            &shown(world, &world.get(&data, "_width").await?, ' ', "").await?;
                        shown_2.push_str("X");
                        Val::from(shown_2)
                    }
                    .to_text(),
                )
                .await?;
                Val::from(shown_1)
            };
        } else {
            s = call(
                world,
                "builtins:format",
                Args::new([data.clone(), text("X")]),
            )
            .await?;
        }
        let anchor = world
            .call(
                &data,
                "yaml_anchor",
                Args::default().with("any", Val::Bool(true)),
            )
            .await?;
        world
            .call(
                &this,
                "insert_underscore",
                Args::new([
                    text("0x"),
                    s.clone(),
                    world.get(&data, "_underscore").await?,
                ])
                .with("anchor", anchor.clone()),
            )
            .await
    })
}

/// `ruamel.yaml.representer:RoundTripRepresenter.represent_scalar_float`
fn round_trip_representer_represent_scalar_float(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        let mut value = Val::None;
        let anchor = world
            .call(
                &data,
                "yaml_anchor",
                Args::default().with("any", Val::Bool(true)),
            )
            .await?;
        if (!equal(world, &data, &data).await?)
            || ((equal(world, &data, &Val::Float(0.0)).await?)
                && (equal(world, &data, &Val::Float(1.0)).await?))
        {
            value = text(".nan");
        } else if equal(world, &data, &world.get(&this, "inf_value").await?).await? {
            value = text(".inf");
        } else if equal(
            world,
            &data,
            &negative(world, &world.get(&this, "inf_value").await?).await?,
        )
        .await?
        {
            value = text("-.inf");
        }
        if world.is_true(&value).await? {
            return world
                .call(
                    &this,
                    "represent_scalar",
                    Args::new([text("tag:yaml.org,2002:float"), value.clone()])
                        .with("anchor", anchor.clone()),
                )
                .await;
        }
        if (world.get(&data, "_exp").await?.is_none())
            && (ordered(
                world,
                &world.get(&data, "_prec").await?,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?)
            && (equal(
                world,
                &world.get(&data, "_prec").await?,
                &op(
                    world,
                    Op::Sub,
                    &world.get(&data, "_width").await?,
                    &Val::Int(1),
                )
                .await?,
            )
            .await?)
        {
            value = {
                let mut shown_1 = String::new();
                shown_1 += &shown(
                    world,
                    &if world.is_true(&world.get(&data, "_m_sign").await?).await? {
                        world.get(&data, "_m_sign").await?
                    } else {
                        text("")
                    },
                    ' ',
                    "",
                )
                .await?;
                shown_1 += &shown(
                    world,
                    &call(
                        world,
                        "builtins:abs",
                        Args::new([call(world, "builtins:int", Args::new([data.clone()])).await?]),
                    )
                    .await?,
                    ' ',
                    "d",
                )
                .await?;
                shown_1.push_str(".");
                Val::from(shown_1)
            };
        } else if world.get(&data, "_exp").await?.is_none() {
            let prec = world.get(&data, "_prec").await?;
            let ms = if world.is_true(&world.get(&data, "_m_sign").await?).await? {
                world.get(&data, "_m_sign").await?
            } else {
                text("")
            };
            if ordered(world, &prec, &Val::Int(0), std::cmp::Ordering::is_lt).await? {
                value = {
                    let mut shown_2 = String::new();
                    shown_2 += &shown(world, &ms, ' ', "").await?;
                    shown_2 += &shown(
                        world,
                        &call(
                            world,
                            "builtins:abs",
                            Args::new([
                                call(world, "builtins:int", Args::new([data.clone()])).await?
                            ]),
                        )
                        .await?,
                        ' ',
                        &{
                            let mut shown_3 = String::new();
                            shown_3.push_str("0");
                            shown_3 += &shown(
                                world,
                                &op(
                                    world,
                                    Op::Sub,
                                    &world.get(&data, "_width").await?,
                                    &call(world, "builtins:len", Args::new([ms.clone()])).await?,
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_3.push_str("d");
                            Val::from(shown_3)
                        }
                        .to_text(),
                    )
                    .await?;
                    Val::from(shown_2)
                };
            } else {
                value = {
                    let mut shown_4 = String::new();
                    shown_4 += &shown(world, &ms, ' ', "").await?;
                    shown_4 += &shown(
                        world,
                        &call(world, "builtins:abs", Args::new([data.clone()])).await?,
                        ' ',
                        &{
                            let mut shown_5 = String::new();
                            shown_5.push_str("0");
                            shown_5 += &shown(
                                world,
                                &op(
                                    world,
                                    Op::Sub,
                                    &world.get(&data, "_width").await?,
                                    &call(world, "builtins:len", Args::new([ms.clone()])).await?,
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_5.push_str(".");
                            shown_5 += &shown(
                                world,
                                &op(
                                    world,
                                    Op::Sub,
                                    &op(world, Op::Sub, &world.get(&data, "_width").await?, &prec)
                                        .await?,
                                    &Val::Int(1),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_5.push_str("f");
                            Val::from(shown_5)
                        }
                        .to_text(),
                    )
                    .await?;
                    Val::from(shown_4)
                };
                if (equal(world, &prec, &Val::Int(0)).await?)
                    || ((equal(world, &prec, &Val::Int(1)).await?)
                        && (!equal(world, &ms, &text("")).await?))
                {
                    value = world
                        .call(&value, "replace", Args::new([text("0."), text(".")]))
                        .await?;
                }
            }
            while ordered(
                world,
                &call(world, "builtins:len", Args::new([value.clone()])).await?,
                &world.get(&data, "_width").await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                value = change(world, Op::Add, &value, &text("0")).await?;
            }
        } else {
            let [part_8, part_9] = unpack(
                world,
                &world
                    .call(
                        &{
                            let mut shown_6 = String::new();
                            shown_6 += &shown(
                                world,
                                &data,
                                ' ',
                                &{
                                    let mut shown_7 = String::new();
                                    shown_7 +=
                                        &shown(world, &world.get(&data, "_width").await?, ' ', "")
                                            .await?;
                                    shown_7.push_str(".");
                                    shown_7 += &shown(
                                        world,
                                        &op(
                                            world,
                                            Op::Add,
                                            &world.get(&data, "_width").await?,
                                            &if world
                                                .is_true(&world.get(&data, "_m_sign").await?)
                                                .await?
                                            {
                                                Val::Int(1)
                                            } else {
                                                Val::Int(0)
                                            },
                                        )
                                        .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_7.push_str("e");
                                    Val::from(shown_7)
                                }
                                .to_text(),
                            )
                            .await?;
                            Val::from(shown_6)
                        },
                        "split",
                        Args::new([text("e")]),
                    )
                    .await?,
            )
            .await?;
            let mut m = part_8;
            let es = part_9;
            let mut w = if ordered(
                world,
                &world.get(&data, "_prec").await?,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                world.get(&data, "_width").await?
            } else {
                op(
                    world,
                    Op::Add,
                    &world.get(&data, "_width").await?,
                    &Val::Int(1),
                )
                .await?
            };
            if ordered(world, &data, &Val::Int(0), std::cmp::Ordering::is_lt).await? {
                w = change(world, Op::Add, &w, &Val::Int(1)).await?;
            }
            m = item(
                world,
                &m,
                &slice(world, Val::None, w.clone(), Val::None).await?,
            )
            .await?;
            let mut e = call(world, "builtins:int", Args::new([es.clone()])).await?;
            let [part_10, part_11] = unpack(
                world,
                &world.call(&m, "split", Args::new([text(".")])).await?,
            )
            .await?;
            let mut m1 = part_10;
            let mut m2 = part_11;
            while ordered(
                world,
                &op(
                    world,
                    Op::Add,
                    &call(world, "builtins:len", Args::new([m1.clone()])).await?,
                    &call(world, "builtins:len", Args::new([m2.clone()])).await?,
                )
                .await?,
                &op(
                    world,
                    Op::Sub,
                    &world.get(&data, "_width").await?,
                    &if ordered(
                        world,
                        &world.get(&data, "_prec").await?,
                        &Val::Int(0),
                        std::cmp::Ordering::is_ge,
                    )
                    .await?
                    {
                        Val::Int(1)
                    } else {
                        Val::Int(0)
                    },
                )
                .await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                m2 = change(world, Op::Add, &m2, &text("0")).await?;
            }
            if world.is_true(&world.get(&data, "_m_sign").await?).await?
                && (ordered(world, &data, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
            {
                m1 = op(world, Op::Add, &text("+"), &m1).await?;
            }
            let esgn = if world.is_true(&world.get(&data, "_e_sign").await?).await? {
                text("+")
            } else {
                text("")
            };
            if ordered(
                world,
                &world.get(&data, "_prec").await?,
                &Val::Int(0),
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                if !equal(world, &m2, &text("0")).await? {
                    e = change(
                        world,
                        Op::Sub,
                        &e,
                        &call(world, "builtins:len", Args::new([m2.clone()])).await?,
                    )
                    .await?;
                } else {
                    m2 = text("");
                }
                while ordered(
                    world,
                    &op(
                        world,
                        Op::Sub,
                        &op(
                            world,
                            Op::Add,
                            &call(world, "builtins:len", Args::new([m1.clone()])).await?,
                            &call(world, "builtins:len", Args::new([m2.clone()])).await?,
                        )
                        .await?,
                        &if world.is_true(&world.get(&data, "_m_sign").await?).await? {
                            Val::Int(1)
                        } else {
                            Val::Int(0)
                        },
                    )
                    .await?,
                    &world.get(&data, "_width").await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?
                {
                    m2 = change(world, Op::Add, &m2, &text("0")).await?;
                    e = change(world, Op::Sub, &e, &Val::Int(1)).await?;
                }
                value = op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &op(world, Op::Add, &m1, &m2).await?,
                        &world.get(&data, "_exp").await?,
                    )
                    .await?,
                    &{
                        let mut shown_12 = String::new();
                        shown_12 += &shown(
                            world,
                            &e,
                            ' ',
                            &{
                                let mut shown_13 = String::new();
                                shown_13 += &shown(world, &esgn, ' ', "").await?;
                                shown_13.push_str("0");
                                shown_13 +=
                                    &shown(world, &world.get(&data, "_e_width").await?, ' ', "")
                                        .await?;
                                shown_13.push_str("d");
                                Val::from(shown_13)
                            }
                            .to_text(),
                        )
                        .await?;
                        Val::from(shown_12)
                    },
                )
                .await?;
            } else if equal(world, &world.get(&data, "_prec").await?, &Val::Int(0)).await? {
                e = change(
                    world,
                    Op::Sub,
                    &e,
                    &call(world, "builtins:len", Args::new([m2.clone()])).await?,
                )
                .await?;
                value = op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Add,
                            &op(world, Op::Add, &m1, &m2).await?,
                            &text("."),
                        )
                        .await?,
                        &world.get(&data, "_exp").await?,
                    )
                    .await?,
                    &{
                        let mut shown_14 = String::new();
                        shown_14 += &shown(
                            world,
                            &e,
                            ' ',
                            &{
                                let mut shown_15 = String::new();
                                shown_15 += &shown(world, &esgn, ' ', "").await?;
                                shown_15.push_str("0");
                                shown_15 +=
                                    &shown(world, &world.get(&data, "_e_width").await?, ' ', "")
                                        .await?;
                                shown_15.push_str("d");
                                Val::from(shown_15)
                            }
                            .to_text(),
                        )
                        .await?;
                        Val::from(shown_14)
                    },
                )
                .await?;
            } else {
                if ordered(
                    world,
                    &world.get(&data, "_m_lead0").await?,
                    &Val::Int(0),
                    std::cmp::Ordering::is_gt,
                )
                .await?
                {
                    m2 = op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Add,
                            &op(
                                world,
                                Op::Mul,
                                &text("0"),
                                &op(
                                    world,
                                    Op::Sub,
                                    &world.get(&data, "_m_lead0").await?,
                                    &Val::Int(1),
                                )
                                .await?,
                            )
                            .await?,
                            &m1,
                        )
                        .await?,
                        &m2,
                    )
                    .await?;
                    m1 = text("0");
                    m2 = item(
                        world,
                        &m2,
                        &slice(
                            world,
                            Val::None,
                            negative(world, &world.get(&data, "_m_lead0").await?).await?,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?;
                    e = change(world, Op::Add, &e, &world.get(&data, "_m_lead0").await?).await?;
                }
                while ordered(
                    world,
                    &call(world, "builtins:len", Args::new([m1.clone()])).await?,
                    &world.get(&data, "_prec").await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?
                {
                    m1 =
                        change(world, Op::Add, &m1, &item(world, &m2, &Val::Int(0)).await?).await?;
                    m2 = item(
                        world,
                        &m2,
                        &slice(world, Val::Int(1), Val::None, Val::None).await?,
                    )
                    .await?;
                    e = change(world, Op::Sub, &e, &Val::Int(1)).await?;
                }
                value = op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Add,
                            &op(world, Op::Add, &m1, &text(".")).await?,
                            &m2,
                        )
                        .await?,
                        &world.get(&data, "_exp").await?,
                    )
                    .await?,
                    &{
                        let mut shown_16 = String::new();
                        shown_16 += &shown(
                            world,
                            &e,
                            ' ',
                            &{
                                let mut shown_17 = String::new();
                                shown_17 += &shown(world, &esgn, ' ', "").await?;
                                shown_17.push_str("0");
                                shown_17 +=
                                    &shown(world, &world.get(&data, "_e_width").await?, ' ', "")
                                        .await?;
                                shown_17.push_str("d");
                                Val::from(shown_17)
                            }
                            .to_text(),
                        )
                        .await?;
                        Val::from(shown_16)
                    },
                )
                .await?;
            }
        }
        if value.is_none() {
            value = world
                .call(
                    &call(world, "builtins:repr", Args::new([data.clone()])).await?,
                    "lower",
                    Args::default(),
                )
                .await?;
        }
        world
            .call(
                &this,
                "represent_scalar",
                Args::new([text("tag:yaml.org,2002:float"), value.clone()])
                    .with("anchor", anchor.clone()),
            )
            .await
    })
}

/// `ruamel.yaml.representer:RoundTripRepresenter.represent_sequence`
fn round_trip_representer_represent_sequence(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut tag = locals.take("tag");
        let sequence = locals.take("sequence");
        let mut flow_style = locals.take("flow_style");
        let value = list(vec![]);
        let mut done_1 = block(async {
            flow_style = world
                .call(
                    &world.get(&sequence, "fa").await?,
                    "flow_style",
                    Args::new([flow_style.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async {
                    flow_style = flow_style.clone();
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        let mut anchor = Val::None;
        let mut done_3 = block(async {
            anchor = world
                .call(&sequence, "yaml_anchor", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:AttributeError")?).await? {
                done_3 = block(async {
                    anchor = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_3?;
        if world
            .is_instance(&tag, &world.name("builtins:str")?)
            .await?
        {
            tag = call(
                world,
                "ruamel.yaml.representer:Tag",
                Args::default().with("suffix", tag.clone()),
            )
            .await?;
        }
        let node = call(
            world,
            "ruamel.yaml.representer:SequenceNode",
            Args::new([tag.clone(), value.clone()])
                .with("flow_style", flow_style.clone())
                .with("anchor", anchor.clone()),
        )
        .await?;
        if !world.get(&this, "alias_key").await?.is_none() {
            let new_5 = node.clone();
            put_item(
                world,
                &world.get(&this, "represented_objects").await?,
                &world.get(&this, "alias_key").await?,
                new_5,
            )
            .await?;
        }
        let mut best_style = Val::Bool(true);
        let mut item_comments = Val::None;
        let mut done_6 = block(async {
            let comment = call(
                world,
                "builtins:getattr",
                Args::new([
                    sequence.clone(),
                    world
                        .look_up("ruamel.yaml.representer:comment_attrib")
                        .await?,
                ]),
            )
            .await?;
            world
                .set(&node, "comment", world.get(&comment, "comment").await?)
                .await?;
            let mut ct = Val::None;
            if world.is_true(&world.get(&node, "comment").await?).await?
                && world
                    .is_true(&item(world, &world.get(&node, "comment").await?, &Val::Int(1)).await?)
                    .await?
            {
                let mut each_7 = Each::of(
                    world,
                    &item(world, &world.get(&node, "comment").await?, &Val::Int(1)).await?,
                )
                .await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    ct = thing_8;
                    world.call(&ct, "reset", Args::default()).await?;
                }
            }
            item_comments = world.get(&comment, "items").await?;
            let mut each_9 = Each::of(
                world,
                &world
                    .call(&item_comments, "values", Args::default())
                    .await?,
            )
            .await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let v = thing_10;
                if world.is_true(&v).await?
                    && world.is_true(&item(world, &v, &Val::Int(1)).await?).await?
                {
                    let mut each_11 =
                        Each::of(world, &item(world, &v, &Val::Int(1)).await?).await?;
                    while let Some(thing_12) = each_11.next(world).await? {
                        ct = thing_12;
                        world.call(&ct, "reset", Args::default()).await?;
                    }
                }
            }
            item_comments = world.get(&comment, "items").await?;
            if world.get(&node, "comment").await?.is_none() {
                world
                    .set(&node, "comment", world.get(&comment, "comment").await?)
                    .await?;
            } else {
                world
                    .set(
                        &node,
                        "comment",
                        item(
                            world,
                            &world.get(&comment, "comment").await?,
                            &slice(world, Val::None, Val::None, Val::None).await?,
                        )
                        .await?,
                    )
                    .await?;
            }
            let mut done_13 = block(async {
                world
                    .call(
                        &world.get(&node, "comment").await?,
                        "append",
                        Args::new([world.get(&comment, "end").await?]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_14) = &done_13 {
                let error_14 = error_14.clone();
                if takes(world, &error_14, &world.name("builtins:AttributeError")?).await? {
                    done_13 = block(async { Ok(Flow::Next) }).await;
                }
            }
            done_13?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_15) = &done_6 {
            let error_15 = error_15.clone();
            if takes(world, &error_15, &world.name("builtins:AttributeError")?).await? {
                done_6 = block(async {
                    item_comments = NewDict::default().done();
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_6?;
        let mut each_16 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([sequence.clone()])).await?,
        )
        .await?;
        while let Some(thing_17) = each_16.next(world).await? {
            let [part_18, part_19] = unpack(world, &thing_17).await?;
            let idx = part_18;
            let item_ = part_19;
            let node_item = world
                .call(&this, "represent_data", Args::new([item_.clone()]))
                .await?;
            world
                .call(
                    &this,
                    "merge_comments",
                    Args::new([
                        node_item.clone(),
                        world
                            .call(&item_comments, "get", Args::new([idx.clone()]))
                            .await?,
                    ]),
                )
                .await?;
            if !(world
                .is_instance(
                    &node_item,
                    &world.look_up("ruamel.yaml.representer:ScalarNode").await?,
                )
                .await?
                && !(world
                    .is_true(&world.get(&node_item, "style").await?)
                    .await?))
            {
                best_style = Val::Bool(false);
            }
            world
                .call(&value, "append", Args::new([node_item.clone()]))
                .await?;
        }
        if flow_style.is_none() {
            if (!equal(
                world,
                &call(world, "builtins:len", Args::new([sequence.clone()])).await?,
                &Val::Int(0),
            )
            .await?)
                && (!world.get(&this, "default_flow_style").await?.is_none())
            {
                world
                    .set(
                        &node,
                        "flow_style",
                        world.get(&this, "default_flow_style").await?,
                    )
                    .await?;
            } else {
                world.set(&node, "flow_style", best_style.clone()).await?;
            }
        }
        Ok(node.clone())
    })
}

/// `ruamel.yaml.representer:RoundTripRepresenter.merge_comments`
fn round_trip_representer_merge_comments(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let node = locals.take("node");
        let comments = locals.take("comments");
        if comments.is_none() {
            if !(world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([node.clone(), text("comment")]),
                    )
                    .await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
            return Ok(node.clone());
        }
        if !call(
            world,
            "builtins:getattr",
            Args::new([node.clone(), text("comment"), Val::None]),
        )
        .await?
        .is_none()
        {
            let mut each_1 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([comments.clone()])).await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let [part_3, part_4] = unpack(world, &thing_2).await?;
                let idx = part_3;
                let val = part_4;
                if ordered(
                    world,
                    &idx,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([world.get(&node, "comment").await?]),
                    )
                    .await?,
                    std::cmp::Ordering::is_ge,
                )
                .await?
                {
                    continue;
                }
                let nc = item(world, &world.get(&node, "comment").await?, &idx).await?;
                if !nc.is_none() {
                    if !(val.is_none() || (equal(world, &val, &nc).await?)) {
                        return Err(raised(
                            world,
                            &call(world, "builtins:AssertionError", Args::default()).await?,
                        )
                        .await);
                    }
                    put_item(world, &comments, &idx, nc.clone()).await?;
                }
            }
        }
        world.set(&node, "comment", comments.clone()).await?;
        Ok(node.clone())
    })
}

/// `ruamel.yaml.representer:RoundTripRepresenter.represent_key`
fn round_trip_representer_represent_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        if world
            .is_instance(
                &data,
                &world
                    .look_up("ruamel.yaml.representer:CommentedKeySeq")
                    .await?,
            )
            .await?
        {
            world.set(&this, "alias_key", Val::None).await?;
            return world
                .call(
                    &this,
                    "represent_sequence",
                    Args::new([text("tag:yaml.org,2002:seq"), data.clone()])
                        .with("flow_style", Val::Bool(true)),
                )
                .await;
        }
        if world
            .is_instance(
                &data,
                &world
                    .look_up("ruamel.yaml.representer:CommentedKeyMap")
                    .await?,
            )
            .await?
        {
            world.set(&this, "alias_key", Val::None).await?;
            return world
                .call(
                    &this,
                    "represent_mapping",
                    Args::new([text("tag:yaml.org,2002:map"), data.clone()])
                        .with("flow_style", Val::Bool(true)),
                )
                .await;
        }
        world
            .call(
                &world
                    .look_up("ruamel.yaml.representer:SafeRepresenter")
                    .await?,
                "represent_key",
                Args::new([this.clone(), data.clone()]),
            )
            .await
    })
}

/// `ruamel.yaml.representer:RoundTripRepresenter.represent_mapping`
fn round_trip_representer_represent_mapping(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut tag = locals.take("tag");
        let mapping = locals.take("mapping");
        let mut flow_style = locals.take("flow_style");
        let value = list(vec![]);
        let mut done_1 = block(async {
            flow_style = world
                .call(
                    &world.get(&mapping, "fa").await?,
                    "flow_style",
                    Args::new([flow_style.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async {
                    flow_style = flow_style.clone();
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        let mut anchor = Val::None;
        let mut done_3 = block(async {
            anchor = world.call(&mapping, "yaml_anchor", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:AttributeError")?).await? {
                done_3 = block(async {
                    anchor = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_3?;
        if world
            .is_instance(&tag, &world.name("builtins:str")?)
            .await?
        {
            tag = call(
                world,
                "ruamel.yaml.representer:Tag",
                Args::default().with("suffix", tag.clone()),
            )
            .await?;
        }
        let node = call(
            world,
            "ruamel.yaml.representer:MappingNode",
            Args::new([tag.clone(), value.clone()])
                .with("flow_style", flow_style.clone())
                .with("anchor", anchor.clone()),
        )
        .await?;
        if !world.get(&this, "alias_key").await?.is_none() {
            let new_5 = node.clone();
            put_item(
                world,
                &world.get(&this, "represented_objects").await?,
                &world.get(&this, "alias_key").await?,
                new_5,
            )
            .await?;
        }
        let mut best_style = Val::Bool(true);
        let mut item_comments = Val::None;
        let mut done_6 = block(async {
            let comment = call(
                world,
                "builtins:getattr",
                Args::new([
                    mapping.clone(),
                    world
                        .look_up("ruamel.yaml.representer:comment_attrib")
                        .await?,
                ]),
            )
            .await?;
            if world.get(&node, "comment").await?.is_none() {
                world
                    .set(&node, "comment", world.get(&comment, "comment").await?)
                    .await?;
            } else {
                world
                    .set(
                        &node,
                        "comment",
                        item(
                            world,
                            &world.get(&comment, "comment").await?,
                            &slice(world, Val::None, Val::None, Val::None).await?,
                        )
                        .await?,
                    )
                    .await?;
            }
            let mut ct = Val::None;
            if world.is_true(&world.get(&node, "comment").await?).await?
                && world
                    .is_true(&item(world, &world.get(&node, "comment").await?, &Val::Int(1)).await?)
                    .await?
            {
                let mut each_7 = Each::of(
                    world,
                    &item(world, &world.get(&node, "comment").await?, &Val::Int(1)).await?,
                )
                .await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    ct = thing_8;
                    world.call(&ct, "reset", Args::default()).await?;
                }
            }
            item_comments = world.get(&comment, "items").await?;
            if world.get(&this, "dumper.comment_handling").await?.is_none() {
                let mut each_9 = Each::of(
                    world,
                    &world
                        .call(&item_comments, "values", Args::default())
                        .await?,
                )
                .await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    let v = thing_10;
                    if world.is_true(&v).await?
                        && world.is_true(&item(world, &v, &Val::Int(1)).await?).await?
                    {
                        let mut each_11 =
                            Each::of(world, &item(world, &v, &Val::Int(1)).await?).await?;
                        while let Some(thing_12) = each_11.next(world).await? {
                            ct = thing_12;
                            world.call(&ct, "reset", Args::default()).await?;
                        }
                    }
                }
                let mut done_13 = block(async {
                    world
                        .call(
                            &world.get(&node, "comment").await?,
                            "append",
                            Args::new([world.get(&comment, "end").await?]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_14) = &done_13 {
                    let error_14 = error_14.clone();
                    if takes(world, &error_14, &world.name("builtins:AttributeError")?).await? {
                        done_13 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                done_13?;
            } else {
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_15) = &done_6 {
            let error_15 = error_15.clone();
            if takes(world, &error_15, &world.name("builtins:AttributeError")?).await? {
                done_6 = block(async {
                    item_comments = NewDict::default().done();
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_6?;
        let merge_value = call(
            world,
            "builtins:getattr",
            Args::new([
                mapping.clone(),
                world
                    .look_up("ruamel.yaml.representer:merge_attrib")
                    .await?,
                list(vec![]),
            ]),
        )
        .await?;
        let mut merge_pos = Val::None;
        let mut done_16 = block(async {
            merge_pos = world.get(&merge_value, "merge_pos").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_17) = &done_16 {
            let error_17 = error_17.clone();
            if takes(
                world,
                &error_17,
                &Val::tuple([
                    world.name("builtins:AttributeError")?,
                    world.name("builtins:IndexError")?,
                ]),
            )
            .await?
            {
                done_16 = block(async {
                    merge_pos = Val::Int(0);
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_16?;
        let mut item_count = Val::Int(0);
        let mut items = Val::None;
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([merge_value.clone()])).await?,
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            items = world
                .call(&mapping, "non_merged_items", Args::default())
                .await?;
        } else {
            items = world.call(&mapping, "items", Args::default()).await?;
        }
        let mut nvc = Val::None;
        let mut each_18 = Each::of(world, &items).await?;
        while let Some(thing_19) = each_18.next(world).await? {
            let [part_20, part_21] = unpack(world, &thing_19).await?;
            let item_key = part_20;
            let item_value = part_21;
            item_count = change(world, Op::Add, &item_count, &Val::Int(1)).await?;
            let node_key = world
                .call(&this, "represent_key", Args::new([item_key.clone()]))
                .await?;
            let node_value = world
                .call(&this, "represent_data", Args::new([item_value.clone()]))
                .await?;
            let item_comment = world
                .call(&item_comments, "get", Args::new([item_key.clone()]))
                .await?;
            if world.is_true(&item_comment).await? {
                world
                    .set(
                        &node_key,
                        "comment",
                        item(
                            world,
                            &item_comment,
                            &slice(world, Val::None, Val::Int(2), Val::None).await?,
                        )
                        .await?,
                    )
                    .await?;
                nvc = call(
                    world,
                    "builtins:getattr",
                    Args::new([node_value.clone(), text("comment"), Val::None]),
                )
                .await?;
                if !nvc.is_none() {
                    put_item(
                        world,
                        &nvc,
                        &Val::Int(0),
                        item(world, &item_comment, &Val::Int(2)).await?,
                    )
                    .await?;
                    put_item(
                        world,
                        &nvc,
                        &Val::Int(1),
                        item(world, &item_comment, &Val::Int(3)).await?,
                    )
                    .await?;
                } else {
                    world
                        .set(
                            &node_value,
                            "comment",
                            item(
                                world,
                                &item_comment,
                                &slice(world, Val::Int(2), Val::None, Val::None).await?,
                            )
                            .await?,
                        )
                        .await?;
                }
            }
            if !(world
                .is_instance(
                    &node_key,
                    &world.look_up("ruamel.yaml.representer:ScalarNode").await?,
                )
                .await?
                && !(world.is_true(&world.get(&node_key, "style").await?).await?))
            {
                best_style = Val::Bool(false);
            }
            if !(world
                .is_instance(
                    &node_value,
                    &world.look_up("ruamel.yaml.representer:ScalarNode").await?,
                )
                .await?
                && !(world
                    .is_true(&world.get(&node_value, "style").await?)
                    .await?))
            {
                best_style = Val::Bool(false);
            }
            world
                .call(
                    &value,
                    "append",
                    Args::new([Val::tuple([node_key.clone(), node_value.clone()])]),
                )
                .await?;
        }
        if flow_style.is_none() {
            if ((!equal(world, &item_count, &Val::Int(0)).await?)
                || (ordered(
                    world,
                    &call(world, "builtins:len", Args::new([merge_value.clone()])).await?,
                    &Val::Int(0),
                    std::cmp::Ordering::is_gt,
                )
                .await?))
                && (!world.get(&this, "default_flow_style").await?.is_none())
            {
                world
                    .set(
                        &node,
                        "flow_style",
                        world.get(&this, "default_flow_style").await?,
                    )
                    .await?;
            } else {
                world.set(&node, "flow_style", best_style.clone()).await?;
            }
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([merge_value.clone()])).await?,
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            let mut arg = Val::None;
            if world.get(&merge_value, "sequence").await?.is_none() {
                arg = world
                    .call(
                        &this,
                        "represent_data",
                        Args::new([item(world, &merge_value, &Val::Int(0)).await?]),
                    )
                    .await?;
            } else {
                arg = world
                    .call(
                        &this,
                        "represent_data",
                        Args::new([world.get(&merge_value, "sequence").await?]),
                    )
                    .await?;
            }
            world
                .call(
                    &value,
                    "insert",
                    Args::new([
                        merge_pos.clone(),
                        Val::tuple([
                            call(
                                world,
                                "ruamel.yaml.representer:ScalarNode",
                                Args::new([
                                    call(
                                        world,
                                        "ruamel.yaml.representer:Tag",
                                        Args::default()
                                            .with("suffix", text("tag:yaml.org,2002:merge")),
                                    )
                                    .await?,
                                    text("<<"),
                                ]),
                            )
                            .await?,
                            arg.clone(),
                        ]),
                    ]),
                )
                .await?;
        }
        Ok(node.clone())
    })
}

/// `ruamel.yaml.representer:RoundTripRepresenter.represent_omap`
fn round_trip_representer_represent_omap(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut tag = locals.take("tag");
        let omap = locals.take("omap");
        let mut flow_style = locals.take("flow_style");
        let value = list(vec![]);
        let mut done_1 = block(async {
            flow_style = world
                .call(
                    &world.get(&omap, "fa").await?,
                    "flow_style",
                    Args::new([flow_style.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async {
                    flow_style = flow_style.clone();
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        let mut anchor = Val::None;
        let mut done_3 = block(async {
            anchor = world.call(&omap, "yaml_anchor", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:AttributeError")?).await? {
                done_3 = block(async {
                    anchor = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_3?;
        if world
            .is_instance(&tag, &world.name("builtins:str")?)
            .await?
        {
            tag = call(
                world,
                "ruamel.yaml.representer:Tag",
                Args::default().with("suffix", tag.clone()),
            )
            .await?;
        }
        let node = call(
            world,
            "ruamel.yaml.representer:SequenceNode",
            Args::new([tag.clone(), value.clone()])
                .with("flow_style", flow_style.clone())
                .with("anchor", anchor.clone()),
        )
        .await?;
        if !world.get(&this, "alias_key").await?.is_none() {
            let new_5 = node.clone();
            put_item(
                world,
                &world.get(&this, "represented_objects").await?,
                &world.get(&this, "alias_key").await?,
                new_5,
            )
            .await?;
        }
        let best_style = Val::Bool(true);
        let mut item_comments = Val::None;
        let mut done_6 = block(async {
            let comment = call(
                world,
                "builtins:getattr",
                Args::new([
                    omap.clone(),
                    world
                        .look_up("ruamel.yaml.representer:comment_attrib")
                        .await?,
                ]),
            )
            .await?;
            if world.get(&node, "comment").await?.is_none() {
                world
                    .set(&node, "comment", world.get(&comment, "comment").await?)
                    .await?;
            } else {
                world
                    .set(
                        &node,
                        "comment",
                        item(
                            world,
                            &world.get(&comment, "comment").await?,
                            &slice(world, Val::None, Val::None, Val::None).await?,
                        )
                        .await?,
                    )
                    .await?;
            }
            let mut ct = Val::None;
            if world.is_true(&world.get(&node, "comment").await?).await?
                && world
                    .is_true(&item(world, &world.get(&node, "comment").await?, &Val::Int(1)).await?)
                    .await?
            {
                let mut each_7 = Each::of(
                    world,
                    &item(world, &world.get(&node, "comment").await?, &Val::Int(1)).await?,
                )
                .await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    ct = thing_8;
                    world.call(&ct, "reset", Args::default()).await?;
                }
            }
            item_comments = world.get(&comment, "items").await?;
            let mut each_9 = Each::of(
                world,
                &world
                    .call(&item_comments, "values", Args::default())
                    .await?,
            )
            .await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let v = thing_10;
                if world.is_true(&v).await?
                    && world.is_true(&item(world, &v, &Val::Int(1)).await?).await?
                {
                    let mut each_11 =
                        Each::of(world, &item(world, &v, &Val::Int(1)).await?).await?;
                    while let Some(thing_12) = each_11.next(world).await? {
                        ct = thing_12;
                        world.call(&ct, "reset", Args::default()).await?;
                    }
                }
            }
            let mut done_13 = block(async {
                world
                    .call(
                        &world.get(&node, "comment").await?,
                        "append",
                        Args::new([world.get(&comment, "end").await?]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_14) = &done_13 {
                let error_14 = error_14.clone();
                if takes(world, &error_14, &world.name("builtins:AttributeError")?).await? {
                    done_13 = block(async { Ok(Flow::Next) }).await;
                }
            }
            done_13?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_15) = &done_6 {
            let error_15 = error_15.clone();
            if takes(world, &error_15, &world.name("builtins:AttributeError")?).await? {
                done_6 = block(async {
                    item_comments = NewDict::default().done();
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_6?;
        let mut nvc = Val::None;
        let mut each_16 = Each::of(world, &omap).await?;
        while let Some(thing_17) = each_16.next(world).await? {
            let item_key = thing_17;
            let item_val = item(world, &omap, &item_key).await?;
            let node_item = world
                .call(
                    &this,
                    "represent_data",
                    Args::new([{
                        let new_18 = NewDict::default();
                        new_18.put(item_key.clone(), item_val.clone());
                        new_18.done()
                    }]),
                )
                .await?;
            let item_comment = world
                .call(&item_comments, "get", Args::new([item_key.clone()]))
                .await?;
            if world.is_true(&item_comment).await? {
                if world
                    .is_true(&item(world, &item_comment, &Val::Int(1)).await?)
                    .await?
                {
                    world
                        .set(
                            &node_item,
                            "comment",
                            list(vec![
                                Val::None,
                                item(world, &item_comment, &Val::Int(1)).await?,
                            ]),
                        )
                        .await?;
                }
                if !(call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        item(
                            world,
                            &item(world, &world.get(&node_item, "value").await?, &Val::Int(0))
                                .await?,
                            &Val::Int(0),
                        )
                        .await?,
                        text("comment"),
                        Val::None,
                    ]),
                )
                .await?
                .is_none())
                {
                    return Err(raised(
                        world,
                        &call(world, "builtins:AssertionError", Args::default()).await?,
                    )
                    .await);
                }
                let new_19 = list(vec![
                    item(world, &item_comment, &Val::Int(0)).await?,
                    Val::None,
                ]);
                world
                    .set(
                        &item(
                            world,
                            &item(world, &world.get(&node_item, "value").await?, &Val::Int(0))
                                .await?,
                            &Val::Int(0),
                        )
                        .await?,
                        "comment",
                        new_19,
                    )
                    .await?;
                nvc = call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        item(
                            world,
                            &item(world, &world.get(&node_item, "value").await?, &Val::Int(0))
                                .await?,
                            &Val::Int(1),
                        )
                        .await?,
                        text("comment"),
                        Val::None,
                    ]),
                )
                .await?;
                if !nvc.is_none() {
                    put_item(
                        world,
                        &nvc,
                        &Val::Int(0),
                        item(world, &item_comment, &Val::Int(2)).await?,
                    )
                    .await?;
                    put_item(
                        world,
                        &nvc,
                        &Val::Int(1),
                        item(world, &item_comment, &Val::Int(3)).await?,
                    )
                    .await?;
                } else {
                    let new_20 = item(
                        world,
                        &item_comment,
                        &slice(world, Val::Int(2), Val::None, Val::None).await?,
                    )
                    .await?;
                    world
                        .set(
                            &item(
                                world,
                                &item(world, &world.get(&node_item, "value").await?, &Val::Int(0))
                                    .await?,
                                &Val::Int(1),
                            )
                            .await?,
                            "comment",
                            new_20,
                        )
                        .await?;
                }
            }
            world
                .call(&value, "append", Args::new([node_item.clone()]))
                .await?;
        }
        if flow_style.is_none() {
            if !world.get(&this, "default_flow_style").await?.is_none() {
                world
                    .set(
                        &node,
                        "flow_style",
                        world.get(&this, "default_flow_style").await?,
                    )
                    .await?;
            } else {
                world.set(&node, "flow_style", best_style.clone()).await?;
            }
        }
        Ok(node.clone())
    })
}

/// `ruamel.yaml.representer:RoundTripRepresenter.represent_set`
fn round_trip_representer_represent_set(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let setting = locals.take("setting");
        let mut flow_style = Val::Bool(false);
        let tag = call(
            world,
            "ruamel.yaml.representer:Tag",
            Args::default().with("suffix", text("tag:yaml.org,2002:set")),
        )
        .await?;
        let value = list(vec![]);
        flow_style = world
            .call(
                &world.get(&setting, "fa").await?,
                "flow_style",
                Args::new([flow_style.clone()]),
            )
            .await?;
        let mut anchor = Val::None;
        let mut done_1 = block(async {
            anchor = world.call(&setting, "yaml_anchor", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async {
                    anchor = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        let node = call(
            world,
            "ruamel.yaml.representer:MappingNode",
            Args::new([tag.clone(), value.clone()])
                .with("flow_style", flow_style.clone())
                .with("anchor", anchor.clone()),
        )
        .await?;
        if !world.get(&this, "alias_key").await?.is_none() {
            let new_3 = node.clone();
            put_item(
                world,
                &world.get(&this, "represented_objects").await?,
                &world.get(&this, "alias_key").await?,
                new_3,
            )
            .await?;
        }
        let mut best_style = Val::Bool(true);
        let mut item_comments = Val::None;
        let mut done_4 = block(async {
            let comment = call(
                world,
                "builtins:getattr",
                Args::new([
                    setting.clone(),
                    world
                        .look_up("ruamel.yaml.representer:comment_attrib")
                        .await?,
                ]),
            )
            .await?;
            if world.get(&node, "comment").await?.is_none() {
                world
                    .set(&node, "comment", world.get(&comment, "comment").await?)
                    .await?;
            } else {
                world
                    .set(
                        &node,
                        "comment",
                        item(
                            world,
                            &world.get(&comment, "comment").await?,
                            &slice(world, Val::None, Val::None, Val::None).await?,
                        )
                        .await?,
                    )
                    .await?;
            }
            let mut ct = Val::None;
            if world.is_true(&world.get(&node, "comment").await?).await?
                && world
                    .is_true(&item(world, &world.get(&node, "comment").await?, &Val::Int(1)).await?)
                    .await?
            {
                let mut each_5 = Each::of(
                    world,
                    &item(world, &world.get(&node, "comment").await?, &Val::Int(1)).await?,
                )
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    ct = thing_6;
                    world.call(&ct, "reset", Args::default()).await?;
                }
            }
            item_comments = world.get(&comment, "items").await?;
            let mut each_7 = Each::of(
                world,
                &world
                    .call(&item_comments, "values", Args::default())
                    .await?,
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let v = thing_8;
                if world.is_true(&v).await?
                    && world.is_true(&item(world, &v, &Val::Int(1)).await?).await?
                {
                    let mut each_9 = Each::of(world, &item(world, &v, &Val::Int(1)).await?).await?;
                    while let Some(thing_10) = each_9.next(world).await? {
                        ct = thing_10;
                        world.call(&ct, "reset", Args::default()).await?;
                    }
                }
            }
            let mut done_11 = block(async {
                world
                    .call(
                        &world.get(&node, "comment").await?,
                        "append",
                        Args::new([world.get(&comment, "end").await?]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_12) = &done_11 {
                let error_12 = error_12.clone();
                if takes(world, &error_12, &world.name("builtins:AttributeError")?).await? {
                    done_11 = block(async { Ok(Flow::Next) }).await;
                }
            }
            done_11?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_13) = &done_4 {
            let error_13 = error_13.clone();
            if takes(world, &error_13, &world.name("builtins:AttributeError")?).await? {
                done_4 = block(async {
                    item_comments = NewDict::default().done();
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_4?;
        let mut each_14 = Each::of(world, &world.get(&setting, "odict").await?).await?;
        while let Some(thing_15) = each_14.next(world).await? {
            let item_key = thing_15;
            let node_key = world
                .call(&this, "represent_key", Args::new([item_key.clone()]))
                .await?;
            let node_value = world
                .call(&this, "represent_data", Args::new([Val::None]))
                .await?;
            let item_comment = world
                .call(&item_comments, "get", Args::new([item_key.clone()]))
                .await?;
            if world.is_true(&item_comment).await? {
                if !(call(
                    world,
                    "builtins:getattr",
                    Args::new([node_key.clone(), text("comment"), Val::None]),
                )
                .await?
                .is_none())
                {
                    return Err(raised(
                        world,
                        &call(world, "builtins:AssertionError", Args::default()).await?,
                    )
                    .await);
                }
                world
                    .set(
                        &node_key,
                        "comment",
                        item(
                            world,
                            &item_comment,
                            &slice(world, Val::None, Val::Int(2), Val::None).await?,
                        )
                        .await?,
                    )
                    .await?;
            }
            world.set(&node_key, "style", text("?")).await?;
            world
                .set(
                    &node_value,
                    "style",
                    if world.is_true(&flow_style).await? {
                        text("-")
                    } else {
                        text("?")
                    },
                )
                .await?;
            if !(world
                .is_instance(
                    &node_key,
                    &world.look_up("ruamel.yaml.representer:ScalarNode").await?,
                )
                .await?
                && !(world.is_true(&world.get(&node_key, "style").await?).await?))
            {
                best_style = Val::Bool(false);
            }
            if !(world
                .is_instance(
                    &node_value,
                    &world.look_up("ruamel.yaml.representer:ScalarNode").await?,
                )
                .await?
                && !(world
                    .is_true(&world.get(&node_value, "style").await?)
                    .await?))
            {
                best_style = Val::Bool(false);
            }
            world
                .call(
                    &value,
                    "append",
                    Args::new([Val::tuple([node_key.clone(), node_value.clone()])]),
                )
                .await?;
        }
        best_style = best_style.clone();
        Ok(node.clone())
    })
}

/// `ruamel.yaml.representer:RoundTripRepresenter.represent_dict`
fn round_trip_representer_represent_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        let mut tag = Val::None;
        let mut done_1 = block(async {
            let _unused = world.get(&data, "tag").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async {
                    tag = call(
                        world,
                        "ruamel.yaml.representer:Tag",
                        Args::default().with("suffix", text("tag:yaml.org,2002:map")),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        } else if matches!(done_1, Ok(Flow::Next)) {
            done_1 = block(async {
                if world.is_true(&world.get(&data, "tag.trval").await?).await? {
                    if world
                        .is_true(
                            &world
                                .call(
                                    &world.get(&data, "tag").await?,
                                    "startswith",
                                    Args::new([text("!!")]),
                                )
                                .await?,
                        )
                        .await?
                    {
                        tag = call(
                            world,
                            "ruamel.yaml.representer:Tag",
                            Args::default().with(
                                "suffix",
                                op(
                                    world,
                                    Op::Add,
                                    &text("tag:yaml.org,2002:"),
                                    &item(
                                        world,
                                        &world.get(&data, "tag.trval").await?,
                                        &slice(world, Val::Int(2), Val::None, Val::None).await?,
                                    )
                                    .await?,
                                )
                                .await?,
                            ),
                        )
                        .await?;
                    } else {
                        tag = world.get(&data, "tag").await?;
                    }
                } else {
                    tag = call(
                        world,
                        "ruamel.yaml.representer:Tag",
                        Args::default().with("suffix", text("tag:yaml.org,2002:map")),
                    )
                    .await?;
                }
                Ok(Flow::Next)
            })
            .await;
        }
        done_1?;
        world
            .call(
                &this,
                "represent_mapping",
                Args::new([tag.clone(), data.clone()]),
            )
            .await
    })
}

/// `ruamel.yaml.representer:RoundTripRepresenter.represent_list`
fn round_trip_representer_represent_list(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        let mut tag = Val::None;
        let mut done_1 = block(async {
            let _unused = world.get(&data, "tag").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async {
                    tag = call(
                        world,
                        "ruamel.yaml.representer:Tag",
                        Args::default().with("suffix", text("tag:yaml.org,2002:seq")),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        } else if matches!(done_1, Ok(Flow::Next)) {
            done_1 = block(async {
                if world.is_true(&world.get(&data, "tag.trval").await?).await? {
                    if world
                        .is_true(
                            &world
                                .call(
                                    &world.get(&data, "tag").await?,
                                    "startswith",
                                    Args::new([text("!!")]),
                                )
                                .await?,
                        )
                        .await?
                    {
                        tag = call(
                            world,
                            "ruamel.yaml.representer:Tag",
                            Args::default().with(
                                "suffix",
                                op(
                                    world,
                                    Op::Add,
                                    &text("tag:yaml.org,2002:"),
                                    &item(
                                        world,
                                        &world.get(&data, "tag.trval").await?,
                                        &slice(world, Val::Int(2), Val::None, Val::None).await?,
                                    )
                                    .await?,
                                )
                                .await?,
                            ),
                        )
                        .await?;
                    } else {
                        tag = world.get(&data, "tag").await?;
                    }
                } else {
                    tag = call(
                        world,
                        "ruamel.yaml.representer:Tag",
                        Args::default().with("suffix", text("tag:yaml.org,2002:seq")),
                    )
                    .await?;
                }
                Ok(Flow::Next)
            })
            .await;
        }
        done_1?;
        world
            .call(
                &this,
                "represent_sequence",
                Args::new([tag.clone(), data.clone()]),
            )
            .await
    })
}

/// `ruamel.yaml.representer:RoundTripRepresenter.represent_datetime`
fn round_trip_representer_represent_datetime(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut data = locals.take("data");
        let inter = if world
            .is_true(&item(world, &world.get(&data, "_yaml").await?, &text("t")).await?)
            .await?
        {
            text("T")
        } else {
            text(" ")
        };
        let yaml = world.get(&data, "_yaml").await?;
        let mut value = Val::None;
        if false
            && world
                .is_true(&item(world, &yaml, &text("delta")).await?)
                .await?
        {
            data = change(
                world,
                Op::Add,
                &data,
                &item(world, &yaml, &text("delta")).await?,
            )
            .await?;
            value = world
                .call(&data, "isoformat", Args::new([inter.clone()]))
                .await?;
        } else {
            value = world
                .call(
                    &world
                        .call(&data, "isoformat", Args::new([inter.clone()]))
                        .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
        }
        if false
            && world
                .is_true(&item(world, &yaml, &text("tz")).await?)
                .await?
        {
            value = change(
                world,
                Op::Add,
                &value,
                &item(world, &yaml, &text("tz")).await?,
            )
            .await?;
        }
        if world.is_true(&world.get(&data, "tzinfo").await?).await?
            && world
                .is_true(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([world.get(&data, "tzinfo").await?]),
                    )
                    .await?,
                )
                .await?
        {
            if contains(
                world,
                &text("+-"),
                &item(world, &value, &Val::Int(-6)).await?,
            )
            .await?
            {
                value = op(
                    world,
                    Op::Add,
                    &item(
                        world,
                        &value,
                        &slice(world, Val::None, Val::Int(-6), Val::None).await?,
                    )
                    .await?,
                    &call(
                        world,
                        "builtins:str",
                        Args::new([world.get(&data, "tzinfo").await?]),
                    )
                    .await?,
                )
                .await?;
            }
        }
        world
            .call(
                &this,
                "represent_scalar",
                Args::new([text("tag:yaml.org,2002:timestamp"), value.clone()]),
            )
            .await
    })
}

/// `ruamel.yaml.representer:RoundTripRepresenter.represent_tagged_scalar`
fn round_trip_representer_represent_tagged_scalar(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        let mut tag = Val::None;
        let mut done_1 = block(async {
            if equal(world, &world.get(&data, "tag.handle").await?, &text("!!")).await? {
                tag = {
                    let mut shown_2 = String::new();
                    shown_2 +=
                        &shown(world, &world.get(&data, "tag.handle").await?, ' ', "").await?;
                    shown_2.push_str(" ");
                    shown_2 +=
                        &shown(world, &world.get(&data, "tag.suffix").await?, ' ', "").await?;
                    Val::from(shown_2)
                };
            } else {
                tag = world.get(&data, "tag").await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async {
                    tag = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        let mut anchor = Val::None;
        let mut done_4 = block(async {
            anchor = world.call(&data, "yaml_anchor", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:AttributeError")?).await? {
                done_4 = block(async {
                    anchor = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_4?;
        world
            .call(
                &this,
                "represent_scalar",
                Args::new([tag.clone(), world.get(&data, "value").await?])
                    .with("style", world.get(&data, "style").await?)
                    .with("anchor", anchor.clone()),
            )
            .await
    })
}

/// `ruamel.yaml.representer:RoundTripRepresenter.represent_scalar_bool`
fn round_trip_representer_represent_scalar_bool(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        let mut anchor = Val::None;
        let mut done_1 = block(async {
            anchor = world.call(&data, "yaml_anchor", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async {
                    anchor = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        world
            .call(
                &world
                    .look_up("ruamel.yaml.representer:SafeRepresenter")
                    .await?,
                "represent_bool",
                Args::new([this.clone(), data.clone()]).with("anchor", anchor.clone()),
            )
            .await
    })
}

/// `ruamel.yaml.representer:RoundTripRepresenter.represent_yaml_object`
fn round_trip_representer_represent_yaml_object(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let tag = locals.take("tag");
        let data = locals.take("data");
        let flow_style = locals.take("flow_style");
        let mut state = Val::None;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([data.clone(), text("__getstate__")]),
                )
                .await?,
            )
            .await?
        {
            state = world.call(&data, "__getstate__", Args::default()).await?;
        } else {
            state = world
                .call(
                    &world.get(&data, "__dict__").await?,
                    "copy",
                    Args::default(),
                )
                .await?;
        }
        let anchor = world
            .call(
                &state,
                "pop",
                Args::new([
                    world
                        .get(
                            &world.look_up("ruamel.yaml.representer:Anchor").await?,
                            "attrib",
                        )
                        .await?,
                    Val::None,
                ]),
            )
            .await?;
        let res = world
            .call(
                &this,
                "represent_mapping",
                Args::new([tag.clone(), state.clone()]).with("flow_style", flow_style.clone()),
            )
            .await?;
        if !anchor.is_none() {
            world.set(&res, "anchor", anchor.clone()).await?;
        }
        Ok(res.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "ruamel.yaml.representer:BaseRepresenter.__init__",
        base_representer_init
    ),
    code!(
        "ruamel.yaml.representer:BaseRepresenter.serializer",
        base_representer_serializer
    ),
    code!(
        "ruamel.yaml.representer:BaseRepresenter.represent",
        base_representer_represent
    ),
    code!(
        "ruamel.yaml.representer:BaseRepresenter.represent_data",
        base_representer_represent_data
    ),
    code!(
        "ruamel.yaml.representer:BaseRepresenter.represent_key",
        base_representer_represent_key
    ),
    code!(
        "ruamel.yaml.representer:BaseRepresenter.add_representer",
        base_representer_add_representer
    ),
    code!(
        "ruamel.yaml.representer:BaseRepresenter.add_multi_representer",
        base_representer_add_multi_representer
    ),
    code!(
        "ruamel.yaml.representer:BaseRepresenter.represent_scalar",
        base_representer_represent_scalar
    ),
    code!(
        "ruamel.yaml.representer:BaseRepresenter.represent_sequence",
        base_representer_represent_sequence
    ),
    code!(
        "ruamel.yaml.representer:BaseRepresenter.represent_omap",
        base_representer_represent_omap
    ),
    code!(
        "ruamel.yaml.representer:BaseRepresenter.represent_mapping",
        base_representer_represent_mapping
    ),
    code!(
        "ruamel.yaml.representer:BaseRepresenter.ignore_aliases",
        base_representer_ignore_aliases
    ),
    code!(
        "ruamel.yaml.representer:SafeRepresenter.ignore_aliases",
        safe_representer_ignore_aliases
    ),
    code!(
        "ruamel.yaml.representer:SafeRepresenter.represent_none",
        safe_representer_represent_none
    ),
    code!(
        "ruamel.yaml.representer:SafeRepresenter.represent_str",
        safe_representer_represent_str
    ),
    code!(
        "ruamel.yaml.representer:SafeRepresenter.represent_binary",
        safe_representer_represent_binary
    ),
    code!(
        "ruamel.yaml.representer:SafeRepresenter.represent_bool",
        safe_representer_represent_bool
    ),
    code!(
        "ruamel.yaml.representer:SafeRepresenter.represent_int",
        safe_representer_represent_int
    ),
    code!(
        "ruamel.yaml.representer:SafeRepresenter.represent_float",
        safe_representer_represent_float
    ),
    code!(
        "ruamel.yaml.representer:SafeRepresenter.represent_list",
        safe_representer_represent_list
    ),
    code!(
        "ruamel.yaml.representer:SafeRepresenter.represent_dict",
        safe_representer_represent_dict
    ),
    code!(
        "ruamel.yaml.representer:SafeRepresenter.represent_ordereddict",
        safe_representer_represent_ordereddict
    ),
    code!(
        "ruamel.yaml.representer:SafeRepresenter.represent_set",
        safe_representer_represent_set
    ),
    code!(
        "ruamel.yaml.representer:SafeRepresenter.represent_date",
        safe_representer_represent_date
    ),
    code!(
        "ruamel.yaml.representer:SafeRepresenter.represent_datetime",
        safe_representer_represent_datetime
    ),
    code!(
        "ruamel.yaml.representer:SafeRepresenter.represent_yaml_object",
        safe_representer_represent_yaml_object
    ),
    code!(
        "ruamel.yaml.representer:SafeRepresenter.represent_undefined",
        safe_representer_represent_undefined
    ),
    code!(
        "ruamel.yaml.representer:Representer.represent_complex",
        representer_represent_complex
    ),
    code!(
        "ruamel.yaml.representer:Representer.represent_tuple",
        representer_represent_tuple
    ),
    code!(
        "ruamel.yaml.representer:Representer.represent_name",
        representer_represent_name
    ),
    code!(
        "ruamel.yaml.representer:Representer.represent_module",
        representer_represent_module
    ),
    code!(
        "ruamel.yaml.representer:Representer.represent_object",
        representer_represent_object
    ),
    code!(
        "ruamel.yaml.representer:RoundTripRepresenter.__init__",
        round_trip_representer_init
    ),
    code!(
        "ruamel.yaml.representer:RoundTripRepresenter.ignore_aliases",
        round_trip_representer_ignore_aliases
    ),
    code!(
        "ruamel.yaml.representer:RoundTripRepresenter.represent_none",
        round_trip_representer_represent_none
    ),
    code!(
        "ruamel.yaml.representer:RoundTripRepresenter.represent_literal_scalarstring",
        round_trip_representer_represent_literal_scalarstring
    ),
    code!(
        "ruamel.yaml.representer:RoundTripRepresenter.represent_folded_scalarstring",
        round_trip_representer_represent_folded_scalarstring
    ),
    code!(
        "ruamel.yaml.representer:RoundTripRepresenter.represent_single_quoted_scalarstring",
        round_trip_representer_represent_single_quoted_scalarstring
    ),
    code!(
        "ruamel.yaml.representer:RoundTripRepresenter.represent_double_quoted_scalarstring",
        round_trip_representer_represent_double_quoted_scalarstring
    ),
    code!(
        "ruamel.yaml.representer:RoundTripRepresenter.represent_plain_scalarstring",
        round_trip_representer_represent_plain_scalarstring
    ),
    code!(
        "ruamel.yaml.representer:RoundTripRepresenter.insert_underscore",
        round_trip_representer_insert_underscore
    ),
    code!(
        "ruamel.yaml.representer:RoundTripRepresenter.represent_scalar_int",
        round_trip_representer_represent_scalar_int
    ),
    code!(
        "ruamel.yaml.representer:RoundTripRepresenter.represent_binary_int",
        round_trip_representer_represent_binary_int
    ),
    code!(
        "ruamel.yaml.representer:RoundTripRepresenter.represent_octal_int",
        round_trip_representer_represent_octal_int
    ),
    code!(
        "ruamel.yaml.representer:RoundTripRepresenter.represent_hex_int",
        round_trip_representer_represent_hex_int
    ),
    code!(
        "ruamel.yaml.representer:RoundTripRepresenter.represent_hex_caps_int",
        round_trip_representer_represent_hex_caps_int
    ),
    code!(
        "ruamel.yaml.representer:RoundTripRepresenter.represent_scalar_float",
        round_trip_representer_represent_scalar_float
    ),
    code!(
        "ruamel.yaml.representer:RoundTripRepresenter.represent_sequence",
        round_trip_representer_represent_sequence
    ),
    code!(
        "ruamel.yaml.representer:RoundTripRepresenter.merge_comments",
        round_trip_representer_merge_comments
    ),
    code!(
        "ruamel.yaml.representer:RoundTripRepresenter.represent_key",
        round_trip_representer_represent_key
    ),
    code!(
        "ruamel.yaml.representer:RoundTripRepresenter.represent_mapping",
        round_trip_representer_represent_mapping
    ),
    code!(
        "ruamel.yaml.representer:RoundTripRepresenter.represent_omap",
        round_trip_representer_represent_omap
    ),
    code!(
        "ruamel.yaml.representer:RoundTripRepresenter.represent_set",
        round_trip_representer_represent_set
    ),
    code!(
        "ruamel.yaml.representer:RoundTripRepresenter.represent_dict",
        round_trip_representer_represent_dict
    ),
    code!(
        "ruamel.yaml.representer:RoundTripRepresenter.represent_list",
        round_trip_representer_represent_list
    ),
    code!(
        "ruamel.yaml.representer:RoundTripRepresenter.represent_datetime",
        round_trip_representer_represent_datetime
    ),
    code!(
        "ruamel.yaml.representer:RoundTripRepresenter.represent_tagged_scalar",
        round_trip_representer_represent_tagged_scalar
    ),
    code!(
        "ruamel.yaml.representer:RoundTripRepresenter.represent_scalar_bool",
        round_trip_representer_represent_scalar_bool
    ),
    code!(
        "ruamel.yaml.representer:RoundTripRepresenter.represent_yaml_object",
        round_trip_representer_represent_yaml_object
    ),
];
