//! `ruamel.yaml.resolver` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `ruamel.yaml.resolver:BaseResolver.__init__`
fn base_resolver_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let loadumper = locals.take("loadumper");
        world.set(&this, "loadumper", loadumper.clone()).await?;
        if (!world.get(&this, "loadumper").await?.is_none())
            && (call(
                world,
                "builtins:getattr",
                Args::new([
                    world.get(&this, "loadumper").await?,
                    text("_resolver"),
                    Val::None,
                ]),
            )
            .await?
            .is_none())
        {
            let new_1 = world.get(&this, "loadumper").await?;
            world
                .set(&world.get(&this, "loadumper").await?, "_resolver", new_1)
                .await?;
        }
        world.set(&this, "_loader_version", Val::None).await?;
        world
            .set(&this, "resolver_exact_paths", list(vec![]))
            .await?;
        world
            .set(&this, "resolver_prefix_paths", list(vec![]))
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.resolver:BaseResolver.parser`
fn base_resolver_parser(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !world.get(&this, "loadumper").await?.is_none() {
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([world.get(&this, "loadumper").await?, text("typ")]),
                    )
                    .await?,
                )
                .await?
            {
                return world.get(&this, "loadumper.parser").await;
            }
            return world.get(&this, "loadumper._parser").await;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.resolver:BaseResolver.add_implicit_resolver_base`
fn base_resolver_add_implicit_resolver_base(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let tag = locals.take("tag");
        let regexp = locals.take("regexp");
        let mut first = locals.take("first");
        if !contains(
            world,
            &world.get(&cls, "__dict__").await?,
            &text("yaml_implicit_resolvers"),
        )
        .await?
        {
            world
                .set(&cls, "yaml_implicit_resolvers", {
                    let new_1 = NewDict::default();
                    let mut each_2 =
                        Each::of(world, &world.get(&cls, "yaml_implicit_resolvers").await?).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let k = thing_3;
                        new_1.put(
                            k.clone(),
                            item(
                                world,
                                &item(
                                    world,
                                    &world.get(&cls, "yaml_implicit_resolvers").await?,
                                    &k,
                                )
                                .await?,
                                &slice(world, Val::None, Val::None, Val::None).await?,
                            )
                            .await?,
                        );
                    }
                    new_1.done()
                })
                .await?;
        }
        if first.is_none() {
            first = list(vec![Val::None]);
        }
        let mut each_4 = Each::of(world, &first).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let ch = thing_5;
            world
                .call(
                    &world
                        .call(
                            &world.get(&cls, "yaml_implicit_resolvers").await?,
                            "setdefault",
                            Args::new([ch.clone(), list(vec![])]),
                        )
                        .await?,
                    "append",
                    Args::new([Val::tuple([tag.clone(), regexp.clone()])]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.resolver:BaseResolver.add_implicit_resolver`
fn base_resolver_add_implicit_resolver(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let tag = locals.take("tag");
        let regexp = locals.take("regexp");
        let mut first = locals.take("first");
        if !contains(
            world,
            &world.get(&cls, "__dict__").await?,
            &text("yaml_implicit_resolvers"),
        )
        .await?
        {
            world
                .set(&cls, "yaml_implicit_resolvers", {
                    let new_1 = NewDict::default();
                    let mut each_2 =
                        Each::of(world, &world.get(&cls, "yaml_implicit_resolvers").await?).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let k = thing_3;
                        new_1.put(
                            k.clone(),
                            item(
                                world,
                                &item(
                                    world,
                                    &world.get(&cls, "yaml_implicit_resolvers").await?,
                                    &k,
                                )
                                .await?,
                                &slice(world, Val::None, Val::None, Val::None).await?,
                            )
                            .await?,
                        );
                    }
                    new_1.done()
                })
                .await?;
        }
        if first.is_none() {
            first = list(vec![Val::None]);
        }
        let mut each_4 = Each::of(world, &first).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let ch = thing_5;
            world
                .call(
                    &world
                        .call(
                            &world.get(&cls, "yaml_implicit_resolvers").await?,
                            "setdefault",
                            Args::new([ch.clone(), list(vec![])]),
                        )
                        .await?,
                    "append",
                    Args::new([Val::tuple([tag.clone(), regexp.clone()])]),
                )
                .await?;
        }
        world
            .call(
                &world
                    .look_up("ruamel.yaml.resolver:implicit_resolvers")
                    .await?,
                "append",
                Args::new([Val::tuple([
                    list(vec![
                        Val::tuple([Val::Int(1), Val::Int(2)]),
                        Val::tuple([Val::Int(1), Val::Int(1)]),
                    ]),
                    tag.clone(),
                    regexp.clone(),
                    first.clone(),
                ])]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.resolver:BaseResolver.add_path_resolver`
fn base_resolver_add_path_resolver(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let tag = locals.take("tag");
        let path = locals.take("path");
        let mut kind = locals.take("kind");
        if !contains(
            world,
            &world.get(&cls, "__dict__").await?,
            &text("yaml_path_resolvers"),
        )
        .await?
        {
            world
                .set(
                    &cls,
                    "yaml_path_resolvers",
                    world
                        .call(
                            &world.get(&cls, "yaml_path_resolvers").await?,
                            "copy",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
        }
        let new_path = list(vec![]);
        let mut node_check = Val::None;
        let mut index_check = Val::None;
        let mut each_1 = Each::of(world, &path).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let element = thing_2;
            if world
                .is_instance(
                    &element,
                    &Val::tuple([world.name("builtins:list")?, world.name("builtins:tuple")?]),
                )
                .await?
            {
                if equal(
                    world,
                    &call(world, "builtins:len", Args::new([element.clone()])).await?,
                    &Val::Int(2),
                )
                .await?
                {
                    let [part_3, part_4] = unpack(world, &element).await?;
                    node_check = part_3;
                    index_check = part_4;
                } else if equal(
                    world,
                    &call(world, "builtins:len", Args::new([element.clone()])).await?,
                    &Val::Int(1),
                )
                .await?
                {
                    node_check = item(world, &element, &Val::Int(0)).await?;
                    index_check = Val::Bool(true);
                } else {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "ruamel.yaml.resolver:ResolverError",
                            Args::new([{
                                let mut shown_5 = String::new();
                                shown_5.push_str("Invalid path element: ");
                                shown_5 += &shown(world, &element, 's', "").await?;
                                Val::from(shown_5)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
            } else {
                node_check = Val::None;
                index_check = element.clone();
            }
            if is_same(&node_check, &world.name("builtins:str")?) {
                node_check = world.look_up("ruamel.yaml.resolver:ScalarNode").await?;
            } else if is_same(&node_check, &world.name("builtins:list")?) {
                node_check = world.look_up("ruamel.yaml.resolver:SequenceNode").await?;
            } else if is_same(&node_check, &world.name("builtins:dict")?) {
                node_check = world.look_up("ruamel.yaml.resolver:MappingNode").await?;
            } else if (!contains(
                world,
                &list(vec![
                    world.look_up("ruamel.yaml.resolver:ScalarNode").await?,
                    world.look_up("ruamel.yaml.resolver:SequenceNode").await?,
                    world.look_up("ruamel.yaml.resolver:MappingNode").await?,
                ]),
                &node_check,
            )
            .await?)
                && !(world
                    .is_instance(&node_check, &world.name("builtins:str")?)
                    .await?)
                && !node_check.is_none()
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "ruamel.yaml.resolver:ResolverError",
                        Args::new([{
                            let mut shown_6 = String::new();
                            shown_6.push_str("Invalid node checker: ");
                            shown_6 += &shown(world, &node_check, 's', "").await?;
                            Val::from(shown_6)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            if !(world
                .is_instance(
                    &index_check,
                    &Val::tuple([world.name("builtins:str")?, world.name("builtins:int")?]),
                )
                .await?)
                && !index_check.is_none()
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "ruamel.yaml.resolver:ResolverError",
                        Args::new([{
                            let mut shown_7 = String::new();
                            shown_7.push_str("Invalid index checker: ");
                            shown_7 += &shown(world, &index_check, 's', "").await?;
                            Val::from(shown_7)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            world
                .call(
                    &new_path,
                    "append",
                    Args::new([Val::tuple([node_check.clone(), index_check.clone()])]),
                )
                .await?;
        }
        if is_same(&kind, &world.name("builtins:str")?) {
            kind = world.look_up("ruamel.yaml.resolver:ScalarNode").await?;
        } else if is_same(&kind, &world.name("builtins:list")?) {
            kind = world.look_up("ruamel.yaml.resolver:SequenceNode").await?;
        } else if is_same(&kind, &world.name("builtins:dict")?) {
            kind = world.look_up("ruamel.yaml.resolver:MappingNode").await?;
        } else if (!contains(
            world,
            &list(vec![
                world.look_up("ruamel.yaml.resolver:ScalarNode").await?,
                world.look_up("ruamel.yaml.resolver:SequenceNode").await?,
                world.look_up("ruamel.yaml.resolver:MappingNode").await?,
            ]),
            &kind,
        )
        .await?)
            && !kind.is_none()
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.resolver:ResolverError",
                    Args::new([{
                        let mut shown_8 = String::new();
                        shown_8.push_str("Invalid node kind: ");
                        shown_8 += &shown(world, &kind, 's', "").await?;
                        Val::from(shown_8)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let new_9 = tag.clone();
        put_item(
            world,
            &world.get(&cls, "yaml_path_resolvers").await?,
            &Val::tuple([
                call(world, "builtins:tuple", Args::new([new_path.clone()])).await?,
                kind.clone(),
            ]),
            new_9,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.resolver:BaseResolver.descend_resolver`
fn base_resolver_descend_resolver(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let current_node = locals.take("current_node");
        let current_index = locals.take("current_index");
        if !(world
            .is_true(&world.get(&this, "yaml_path_resolvers").await?)
            .await?)
        {
            return Ok(Val::None);
        }
        let exact_paths = NewDict::default().done();
        let prefix_paths = list(vec![]);
        if world.is_true(&current_node).await? {
            let depth = call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "resolver_prefix_paths").await?]),
            )
            .await?;
            let mut each_1 = Each::of(
                world,
                &item(
                    world,
                    &world.get(&this, "resolver_prefix_paths").await?,
                    &Val::Int(-1),
                )
                .await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let [part_3, part_4] = unpack(world, &thing_2).await?;
                let path = part_3;
                let kind = part_4;
                if world
                    .is_true(
                        &world
                            .call(
                                &this,
                                "check_resolver_prefix",
                                Args::new([
                                    depth.clone(),
                                    path.clone(),
                                    kind.clone(),
                                    current_node.clone(),
                                    current_index.clone(),
                                ]),
                            )
                            .await?,
                    )
                    .await?
                {
                    if ordered(
                        world,
                        &call(world, "builtins:len", Args::new([path.clone()])).await?,
                        &depth,
                        std::cmp::Ordering::is_gt,
                    )
                    .await?
                    {
                        world
                            .call(
                                &prefix_paths,
                                "append",
                                Args::new([Val::tuple([path.clone(), kind.clone()])]),
                            )
                            .await?;
                    } else {
                        put_item(
                            world,
                            &exact_paths,
                            &kind,
                            item(
                                world,
                                &world.get(&this, "yaml_path_resolvers").await?,
                                &Val::tuple([path.clone(), kind.clone()]),
                            )
                            .await?,
                        )
                        .await?;
                    }
                }
            }
        } else {
            let mut each_5 =
                Each::of(world, &world.get(&this, "yaml_path_resolvers").await?).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let [part_7, part_8] = unpack(world, &thing_6).await?;
                let path = part_7;
                let kind = part_8;
                if !world.is_true(&path).await? {
                    put_item(
                        world,
                        &exact_paths,
                        &kind,
                        item(
                            world,
                            &world.get(&this, "yaml_path_resolvers").await?,
                            &Val::tuple([path.clone(), kind.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                } else {
                    world
                        .call(
                            &prefix_paths,
                            "append",
                            Args::new([Val::tuple([path.clone(), kind.clone()])]),
                        )
                        .await?;
                }
            }
        }
        world
            .call(
                &world.get(&this, "resolver_exact_paths").await?,
                "append",
                Args::new([exact_paths.clone()]),
            )
            .await?;
        world
            .call(
                &world.get(&this, "resolver_prefix_paths").await?,
                "append",
                Args::new([prefix_paths.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.resolver:BaseResolver.ascend_resolver`
fn base_resolver_ascend_resolver(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world
            .is_true(&world.get(&this, "yaml_path_resolvers").await?)
            .await?)
        {
            return Ok(Val::None);
        }
        world
            .call(
                &world.get(&this, "resolver_exact_paths").await?,
                "pop",
                Args::default(),
            )
            .await?;
        world
            .call(
                &world.get(&this, "resolver_prefix_paths").await?,
                "pop",
                Args::default(),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.resolver:BaseResolver.check_resolver_prefix`
fn base_resolver_check_resolver_prefix(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let depth = locals.take("depth");
        let path = locals.take("path");
        let current_node = locals.take("current_node");
        let current_index = locals.take("current_index");
        let [part_1, part_2] = unpack(
            world,
            &item(
                world,
                &path,
                &op(world, Op::Sub, &depth, &Val::Int(1)).await?,
            )
            .await?,
        )
        .await?;
        let node_check = part_1;
        let index_check = part_2;
        if world
            .is_instance(&node_check, &world.name("builtins:str")?)
            .await?
        {
            if !equal(world, &world.get(&current_node, "tag").await?, &node_check).await? {
                return Ok(Val::Bool(false));
            }
        } else if !node_check.is_none() {
            if !(world.is_instance(&current_node, &node_check).await?) {
                return Ok(Val::Bool(false));
            }
        }
        if matches!(index_check.clone(), Val::Bool(true)) && !current_index.is_none() {
            return Ok(Val::Bool(false));
        }
        if matches!(index_check.clone(), Val::Bool(false))
            || index_check.is_none() && current_index.is_none()
        {
            return Ok(Val::Bool(false));
        }
        if world
            .is_instance(&index_check, &world.name("builtins:str")?)
            .await?
        {
            if !(world
                .is_instance(
                    &current_index,
                    &world.look_up("ruamel.yaml.resolver:ScalarNode").await?,
                )
                .await?
                && (equal(
                    world,
                    &index_check,
                    &world.get(&current_index, "value").await?,
                )
                .await?))
            {
                return Ok(Val::Bool(false));
            }
        } else if world
            .is_instance(&index_check, &world.name("builtins:int")?)
            .await?
            && !(world
                .is_instance(&index_check, &world.name("builtins:bool")?)
                .await?)
        {
            if !equal(world, &index_check, &current_index).await? {
                return Ok(Val::Bool(false));
            }
        }
        Ok(Val::Bool(true))
    })
}

/// `ruamel.yaml.resolver:BaseResolver.resolve`
fn base_resolver_resolve(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let kind = locals.take("kind");
        let value = locals.take("value");
        let mut implicit = locals.take("implicit");
        if (is_same(
            &kind,
            &world.look_up("ruamel.yaml.resolver:ScalarNode").await?,
        )) && world
            .is_true(&item(world, &implicit, &Val::Int(0)).await?)
            .await?
        {
            let mut resolvers = Val::None;
            if equal(world, &value, &text("")).await? {
                resolvers = world
                    .call(
                        &world.get(&this, "yaml_implicit_resolvers").await?,
                        "get",
                        Args::new([text(""), list(vec![])]),
                    )
                    .await?;
            } else {
                resolvers = world
                    .call(
                        &world.get(&this, "yaml_implicit_resolvers").await?,
                        "get",
                        Args::new([item(world, &value, &Val::Int(0)).await?, list(vec![])]),
                    )
                    .await?;
            }
            resolvers = change(
                world,
                Op::Add,
                &resolvers,
                &world
                    .call(
                        &world.get(&this, "yaml_implicit_resolvers").await?,
                        "get",
                        Args::new([Val::None, list(vec![])]),
                    )
                    .await?,
            )
            .await?;
            let mut each_1 = Each::of(world, &resolvers).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let [part_3, part_4] = unpack(world, &thing_2).await?;
                let tag = part_3;
                let regexp = part_4;
                if world
                    .is_true(
                        &world
                            .call(&regexp, "match", Args::new([value.clone()]))
                            .await?,
                    )
                    .await?
                {
                    return call(
                        world,
                        "ruamel.yaml.resolver:Tag",
                        Args::default().with("suffix", tag.clone()),
                    )
                    .await;
                }
            }
            implicit = item(world, &implicit, &Val::Int(1)).await?;
        }
        if world
            .is_true(
                &call(
                    world,
                    "builtins:bool",
                    Args::new([world.get(&this, "yaml_path_resolvers").await?]),
                )
                .await?,
            )
            .await?
        {
            let exact_paths = item(
                world,
                &world.get(&this, "resolver_exact_paths").await?,
                &Val::Int(-1),
            )
            .await?;
            if contains(world, &exact_paths, &kind).await? {
                return call(
                    world,
                    "ruamel.yaml.resolver:Tag",
                    Args::default().with("suffix", item(world, &exact_paths, &kind).await?),
                )
                .await;
            }
            if contains(world, &exact_paths, &Val::None).await? {
                return call(
                    world,
                    "ruamel.yaml.resolver:Tag",
                    Args::default().with("suffix", item(world, &exact_paths, &Val::None).await?),
                )
                .await;
            }
        }
        if is_same(
            &kind,
            &world.look_up("ruamel.yaml.resolver:ScalarNode").await?,
        ) {
            return world.get(&this, "DEFAULT_SCALAR_TAG").await;
        } else if is_same(
            &kind,
            &world.look_up("ruamel.yaml.resolver:SequenceNode").await?,
        ) {
            return world.get(&this, "DEFAULT_SEQUENCE_TAG").await;
        } else if is_same(
            &kind,
            &world.look_up("ruamel.yaml.resolver:MappingNode").await?,
        ) {
            return world.get(&this, "DEFAULT_MAPPING_TAG").await;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.resolver:BaseResolver.processing_version`
fn base_resolver_processing_version(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `ruamel.yaml.resolver:VersionedResolver.__init__`
fn versioned_resolver_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let version = locals.take("version");
        let mut loader = locals.take("loader");
        let loadumper = locals.take("loadumper");
        if loader.is_none() && !loadumper.is_none() {
            loader = loadumper.clone();
        }
        world
            .call(
                &world.look_up("ruamel.yaml.resolver:BaseResolver").await?,
                "__init__",
                Args::new([this.clone(), loader.clone()]),
            )
            .await?;
        world
            .set(
                &this,
                "_loader_version",
                world
                    .call(&this, "get_loader_version", Args::new([version.clone()]))
                    .await?,
            )
            .await?;
        world
            .set(
                &this,
                "_version_implicit_resolver",
                NewDict::default().done(),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.resolver:VersionedResolver.add_version_implicit_resolver`
fn versioned_resolver_add_version_implicit_resolver(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let version = locals.take("version");
        let tag = locals.take("tag");
        let regexp = locals.take("regexp");
        let mut first = locals.take("first");
        if first.is_none() {
            first = list(vec![Val::None]);
        }
        let impl_resolver = world
            .call(
                &world.get(&this, "_version_implicit_resolver").await?,
                "setdefault",
                Args::new([version.clone(), NewDict::default().done()]),
            )
            .await?;
        let mut each_1 = Each::of(world, &first).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let ch = thing_2;
            world
                .call(
                    &world
                        .call(
                            &impl_resolver,
                            "setdefault",
                            Args::new([ch.clone(), list(vec![])]),
                        )
                        .await?,
                    "append",
                    Args::new([Val::tuple([tag.clone(), regexp.clone()])]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.resolver:VersionedResolver.get_loader_version`
fn versioned_resolver_get_loader_version(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let version = locals.take("version");
        if version.is_none()
            || world
                .is_instance(&version, &world.name("builtins:tuple")?)
                .await?
        {
            return Ok(version.clone());
        }
        if world
            .is_instance(&version, &world.name("builtins:list")?)
            .await?
        {
            return call(world, "builtins:tuple", Args::new([version.clone()])).await;
        }
        if !(world
            .is_instance(&version, &world.name("builtins:str")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(world, "builtins:AssertionError", Args::default()).await?,
            )
            .await);
        }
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
        .await
    })
}

/// `ruamel.yaml.resolver:VersionedResolver.versioned_resolver`
fn versioned_resolver_versioned_resolver(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut version = world.get(&this, "processing_version").await?;
        if world
            .is_instance(&version, &world.name("builtins:str")?)
            .await?
        {
            version = call(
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
            .await?;
        }
        if !contains(
            world,
            &world.get(&this, "_version_implicit_resolver").await?,
            &version,
        )
        .await?
        {
            let mut each_1 = Each::of(
                world,
                &world
                    .look_up("ruamel.yaml.resolver:implicit_resolvers")
                    .await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let x = thing_2;
                if contains(world, &item(world, &x, &Val::Int(0)).await?, &version).await? {
                    world
                        .call(
                            &this,
                            "add_version_implicit_resolver",
                            Args::new([
                                version.clone(),
                                item(world, &x, &Val::Int(1)).await?,
                                item(world, &x, &Val::Int(2)).await?,
                                item(world, &x, &Val::Int(3)).await?,
                            ]),
                        )
                        .await?;
                }
            }
        }
        item(
            world,
            &world.get(&this, "_version_implicit_resolver").await?,
            &version,
        )
        .await
    })
}

/// `ruamel.yaml.resolver:VersionedResolver.resolve`
fn versioned_resolver_resolve(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let kind = locals.take("kind");
        let value = locals.take("value");
        let mut implicit = locals.take("implicit");
        if (is_same(
            &kind,
            &world.look_up("ruamel.yaml.resolver:ScalarNode").await?,
        )) && world
            .is_true(&item(world, &implicit, &Val::Int(0)).await?)
            .await?
        {
            let mut resolvers = Val::None;
            if equal(world, &value, &text("")).await? {
                resolvers = world
                    .call(
                        &world.get(&this, "versioned_resolver").await?,
                        "get",
                        Args::new([text(""), list(vec![])]),
                    )
                    .await?;
            } else {
                resolvers = world
                    .call(
                        &world.get(&this, "versioned_resolver").await?,
                        "get",
                        Args::new([item(world, &value, &Val::Int(0)).await?, list(vec![])]),
                    )
                    .await?;
            }
            resolvers = change(
                world,
                Op::Add,
                &resolvers,
                &world
                    .call(
                        &world.get(&this, "versioned_resolver").await?,
                        "get",
                        Args::new([Val::None, list(vec![])]),
                    )
                    .await?,
            )
            .await?;
            let mut each_1 = Each::of(world, &resolvers).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let [part_3, part_4] = unpack(world, &thing_2).await?;
                let tag = part_3;
                let regexp = part_4;
                if world
                    .is_true(
                        &world
                            .call(&regexp, "match", Args::new([value.clone()]))
                            .await?,
                    )
                    .await?
                {
                    return call(
                        world,
                        "ruamel.yaml.resolver:Tag",
                        Args::default().with("suffix", tag.clone()),
                    )
                    .await;
                }
            }
            implicit = item(world, &implicit, &Val::Int(1)).await?;
        }
        if world
            .is_true(
                &call(
                    world,
                    "builtins:bool",
                    Args::new([world.get(&this, "yaml_path_resolvers").await?]),
                )
                .await?,
            )
            .await?
        {
            let exact_paths = item(
                world,
                &world.get(&this, "resolver_exact_paths").await?,
                &Val::Int(-1),
            )
            .await?;
            if contains(world, &exact_paths, &kind).await? {
                return call(
                    world,
                    "ruamel.yaml.resolver:Tag",
                    Args::default().with("suffix", item(world, &exact_paths, &kind).await?),
                )
                .await;
            }
            if contains(world, &exact_paths, &Val::None).await? {
                return call(
                    world,
                    "ruamel.yaml.resolver:Tag",
                    Args::default().with("suffix", item(world, &exact_paths, &Val::None).await?),
                )
                .await;
            }
        }
        if is_same(
            &kind,
            &world.look_up("ruamel.yaml.resolver:ScalarNode").await?,
        ) {
            return world.get(&this, "DEFAULT_SCALAR_TAG").await;
        } else if is_same(
            &kind,
            &world.look_up("ruamel.yaml.resolver:SequenceNode").await?,
        ) {
            return world.get(&this, "DEFAULT_SEQUENCE_TAG").await;
        } else if is_same(
            &kind,
            &world.look_up("ruamel.yaml.resolver:MappingNode").await?,
        ) {
            return world.get(&this, "DEFAULT_MAPPING_TAG").await;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.resolver:VersionedResolver.processing_version`
fn versioned_resolver_processing_version(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut version = Val::None;
        let mut done_1 = block(async {
            version = world.get(&this, "loadumper._scanner.yaml_version").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async {
                    let mut done_3 = block(async {
                        if world
                            .is_true(
                                &call(
                                    world,
                                    "builtins:hasattr",
                                    Args::new([world.get(&this, "loadumper").await?, text("typ")]),
                                )
                                .await?,
                            )
                            .await?
                        {
                            version = world.get(&this, "loadumper.version").await?;
                        } else {
                            version = world
                                .get(&this, "loadumper._serializer.use_version")
                                .await?;
                        }
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_4) = &done_3 {
                        let error_4 = error_4.clone();
                        if takes(world, &error_4, &world.name("builtins:AttributeError")?).await? {
                            done_3 = block(async {
                                version = Val::None;
                                Ok(Flow::Next)
                            })
                            .await;
                        }
                    }
                    done_3?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        if version.is_none() {
            version = world.get(&this, "_loader_version").await?;
            if version.is_none() {
                version = world
                    .look_up("ruamel.yaml.resolver:_DEFAULT_YAML_VERSION")
                    .await?;
            }
        }
        Ok(version.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "ruamel.yaml.resolver:BaseResolver.__init__",
        base_resolver_init
    ),
    code!(
        "ruamel.yaml.resolver:BaseResolver.parser",
        base_resolver_parser
    ),
    code!(
        "ruamel.yaml.resolver:BaseResolver.add_implicit_resolver_base",
        base_resolver_add_implicit_resolver_base
    ),
    code!(
        "ruamel.yaml.resolver:BaseResolver.add_implicit_resolver",
        base_resolver_add_implicit_resolver
    ),
    code!(
        "ruamel.yaml.resolver:BaseResolver.add_path_resolver",
        base_resolver_add_path_resolver
    ),
    code!(
        "ruamel.yaml.resolver:BaseResolver.descend_resolver",
        base_resolver_descend_resolver
    ),
    code!(
        "ruamel.yaml.resolver:BaseResolver.ascend_resolver",
        base_resolver_ascend_resolver
    ),
    code!(
        "ruamel.yaml.resolver:BaseResolver.check_resolver_prefix",
        base_resolver_check_resolver_prefix
    ),
    code!(
        "ruamel.yaml.resolver:BaseResolver.resolve",
        base_resolver_resolve
    ),
    code!(
        "ruamel.yaml.resolver:BaseResolver.processing_version",
        base_resolver_processing_version
    ),
    code!(
        "ruamel.yaml.resolver:VersionedResolver.__init__",
        versioned_resolver_init
    ),
    code!(
        "ruamel.yaml.resolver:VersionedResolver.add_version_implicit_resolver",
        versioned_resolver_add_version_implicit_resolver
    ),
    code!(
        "ruamel.yaml.resolver:VersionedResolver.get_loader_version",
        versioned_resolver_get_loader_version
    ),
    code!(
        "ruamel.yaml.resolver:VersionedResolver.versioned_resolver",
        versioned_resolver_versioned_resolver
    ),
    code!(
        "ruamel.yaml.resolver:VersionedResolver.resolve",
        versioned_resolver_resolve
    ),
    code!(
        "ruamel.yaml.resolver:VersionedResolver.processing_version",
        versioned_resolver_processing_version
    ),
];
