//! `hermes_yaml` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_yaml:_Yaml11Resolver.processing_version`
fn yaml11_resolver_processing_version(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::tuple([Val::Int(1), Val::Int(1)])) })
}

/// `hermes_yaml:_release_loader`
fn release_loader(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let yaml = locals.take("yaml");
        let loader = call(
            world,
            "builtins:getattr",
            Args::new([yaml.clone(), text("_scanner"), Val::None]),
        )
        .await?;
        let mut attr = Val::None;
        if !loader.is_none() {
            let mut each_1 = Each::of(
                world,
                &world.look_up("hermes_yaml:_LOADER_GRAPH_ATTRS").await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                attr = thing_2;
                let scope_3 = call(
                    world,
                    "hermes_yaml:suppress",
                    Args::new([world.name("builtins:AttributeError")?]),
                )
                .await?;
                enter(world, &scope_3).await?;
                let done_4 = block(async {
                    call(
                        world,
                        "builtins:delattr",
                        Args::new([loader.clone(), attr.clone()]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_3, done_4).await? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
        }
        let mut each_5 = Each::of(
            world,
            &world.look_up("hermes_yaml:_YAML_LOADER_ATTRS").await?,
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            attr = thing_6;
            let scope_7 = call(
                world,
                "hermes_yaml:suppress",
                Args::new([world.name("builtins:AttributeError")?]),
            )
            .await?;
            enter(world, &scope_7).await?;
            let done_8 = block(async {
                call(
                    world,
                    "builtins:delattr",
                    Args::new([yaml.clone(), attr.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_7, done_8).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_yaml:_load`
fn load(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let document = locals.take("document");
        let pure = locals.take("pure");
        let yaml = call(
            world,
            "hermes_yaml:YAML",
            Args::default()
                .with("typ", text("safe"))
                .with("pure", pure.clone()),
        )
        .await?;
        world
            .set(&yaml, "version", Val::tuple([Val::Int(1), Val::Int(1)]))
            .await?;
        let done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&yaml, "load", Args::new([document.clone()]))
                    .await?,
            ));
        })
        .await;
        let end_2 = block(async {
            call(
                world,
                "hermes_yaml:_release_loader",
                Args::new([yaml.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_2 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_yaml:text_load`
fn text_load(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stream = locals.take("stream");
        let document = if world
            .is_instance(
                &stream,
                &Val::tuple([world.name("builtins:str")?, world.name("builtins:bytes")?]),
            )
            .await?
        {
            stream.clone()
        } else {
            world.call(&stream, "read", Args::default()).await?
        };
        let yaml = call(
            world,
            "hermes_yaml:YAML",
            Args::default()
                .with("typ", text("base"))
                .with("pure", Val::Bool(true)),
        )
        .await?;
        let done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&yaml, "load", Args::new([document.clone()]))
                    .await?,
            ));
        })
        .await;
        let end_2 = block(async {
            call(
                world,
                "hermes_yaml:_release_loader",
                Args::new([yaml.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_2 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_yaml:safe_dump`
fn safe_dump(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        let stream = locals.take("stream");
        let default_flow_style = locals.take("default_flow_style");
        let sort_keys = locals.take("sort_keys");
        let allow_unicode = locals.take("allow_unicode");
        let width = locals.take("width");
        let yaml = call(
            world,
            "hermes_yaml:YAML",
            Args::default()
                .with("typ", text("safe"))
                .with("pure", Val::Bool(true)),
        )
        .await?;
        world
            .set(
                &yaml,
                "Resolver",
                world.look_up("hermes_yaml:_Yaml11Resolver").await?,
            )
            .await?;
        world
            .set(&yaml, "default_flow_style", default_flow_style.clone())
            .await?;
        world
            .set(&yaml, "allow_unicode", allow_unicode.clone())
            .await?;
        world.set(&yaml, "width", width.clone()).await?;
        world
            .set(&yaml, "sort_base_mapping_type_on_output", sort_keys.clone())
            .await?;
        world
            .call(
                &yaml,
                "indent",
                Args::default()
                    .with("mapping", Val::Int(2))
                    .with("sequence", Val::Int(4))
                    .with("offset", Val::Int(2)),
            )
            .await?;
        world
            .call(
                &world.get(&yaml, "representer").await?,
                "add_multi_representer",
                Args::new([
                    world.name("builtins:dict")?,
                    world.closure(
                        "hermes_yaml:safe_dump.<locals>.<lambda>",
                        &[],
                        safe_dump_lambda,
                        vec![
                            Param {
                                name: "dumper",
                                kind: "",
                                default: None,
                            },
                            Param {
                                name: "d",
                                kind: "",
                                default: None,
                            },
                        ],
                        &[],
                    ),
                ]),
            )
            .await?;
        if !stream.is_none() {
            world
                .call(&yaml, "dump", Args::new([data.clone(), stream.clone()]))
                .await?;
            return Ok(Val::None);
        }
        let output = call(world, "hermes_yaml:StringIO", Args::default()).await?;
        world
            .call(&yaml, "dump", Args::new([data.clone(), output.clone()]))
            .await?;
        world.call(&output, "getvalue", Args::default()).await
    })
}

/// `hermes_yaml:safe_dump.<locals>.<lambda>`
fn safe_dump_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dumper = locals.take("dumper");
        let d = locals.take("d");
        Ok(world
            .call(
                &dumper,
                "represent_dict",
                Args::new([call(world, "builtins:dict", Args::new([d.clone()])).await?]),
            )
            .await?)
    })
}

/// `hermes_yaml:_RoundTripEmitter.expect_first_flow_mapping_key`
fn round_trip_emitter_expect_first_flow_mapping_key(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let closes_empty = Val::Bool(
            world
                .is_instance(
                    &world.get(&this, "event").await?,
                    &world.look_up("hermes_yaml:MappingEndEvent").await?,
                )
                .await?,
        );
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_yaml:_RoundTripEmitter"),
                        this.clone(),
                    ]),
                )
                .await?,
                "expect_first_flow_mapping_key",
                Args::default(),
            )
            .await?;
        if world.is_true(&closes_empty).await?
            && (equal(world, &world.get(&this, "flow_level").await?, &Val::Int(0)).await?)
        {
            world.set(&this, "no_newline", Val::Bool(false)).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_yaml:_move_comments_above_empty_values`
fn move_comments_above_empty_values(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let node = locals.take("node");
        let commentedmap = world.look_up("ruamel.yaml.comments:CommentedMap").await?;
        let commentedseq = world.look_up("ruamel.yaml.comments:CommentedSeq").await?;
        let commentmark = world.look_up("ruamel.yaml.error:CommentMark").await?;
        let commenttoken = world.look_up("ruamel.yaml.tokens:CommentToken").await?;
        let mut value = Val::None;
        if world.is_instance(&node, &commentedseq).await? {
            let mut each_1 = Each::of(world, &node).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                value = thing_2;
                call(
                    world,
                    "hermes_yaml:_move_comments_above_empty_values",
                    Args::new([value.clone()]),
                )
                .await?;
            }
        }
        if !(world.is_instance(&node, &commentedmap).await?) {
            return Ok(Val::None);
        }
        let mut own = Val::None;
        let mut _unused = Val::None;
        let mut after = Val::None;
        let mut each_3 =
            Each::of(world, &world.call(&node, "items", Args::default()).await?).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let key = part_5;
            value = part_6;
            if !(world
                .is_instance(
                    &value,
                    &Val::tuple([world.name("builtins:dict")?, world.name("builtins:list")?]),
                )
                .await?)
                || world.is_true(&value).await?
            {
                call(
                    world,
                    "hermes_yaml:_move_comments_above_empty_values",
                    Args::new([value.clone()]),
                )
                .await?;
                continue;
            }
            let slots = world
                .call(
                    &world.get(&node, "ca.items").await?,
                    "get",
                    Args::new([key.clone()]),
                )
                .await?;
            if !(world.is_true(&slots).await?
                && world
                    .is_true(&item(world, &slots, &Val::Int(3)).await?)
                    .await?)
            {
                continue;
            }
            let above = world
                .call(
                    &text(""),
                    "join",
                    Args::new([list({
                        let mut all_7 = Vec::new();
                        let mut each_8 =
                            Each::of(world, &item(world, &slots, &Val::Int(3)).await?).await?;
                        while let Some(thing_9) = each_8.next(world).await? {
                            let token = thing_9;
                            all_7.push(
                                op(
                                    world,
                                    Op::Add,
                                    &op(
                                        world,
                                        Op::Mul,
                                        &text(" "),
                                        &world.get(&token, "column").await?,
                                    )
                                    .await?,
                                    &world.get(&token, "value").await?,
                                )
                                .await?,
                            );
                        }
                        all_7
                    })]),
                )
                .await?;
            put_item(world, &slots, &Val::Int(3), Val::None).await?;
            if !call(
                world,
                "builtins:getattr",
                Args::new([value.clone(), text("ca"), Val::None]),
            )
            .await?
            .is_none()
            {
                world
                    .call(
                        &world.get(&value, "fa").await?,
                        "set_flow_style",
                        Args::default(),
                    )
                    .await?;
                if world
                    .is_true(&world.get(&value, "ca.comment").await?)
                    .await?
                {
                    let new_10 = Val::None;
                    put_item(
                        world,
                        &world.get(&value, "ca.comment").await?,
                        &Val::Int(1),
                        new_10,
                    )
                    .await?;
                }
            }
            if item(world, &slots, &Val::Int(2)).await?.is_none() {
                put_item(
                    world,
                    &slots,
                    &Val::Int(2),
                    world
                        .call(
                            &commenttoken,
                            "__call__",
                            Args::new([
                                op(world, Op::Add, &text("\n"), &above).await?,
                                world
                                    .call(&commentmark, "__call__", Args::new([Val::Int(0)]))
                                    .await?,
                                Val::None,
                            ]),
                        )
                        .await?,
                )
                .await?;
            } else {
                let [part_11, part_12, part_13] = unpack(
                    world,
                    &world
                        .call(
                            &world
                                .get(&item(world, &slots, &Val::Int(2)).await?, "value")
                                .await?,
                            "partition",
                            Args::new([text("\n")]),
                        )
                        .await?,
                )
                .await?;
                own = part_11;
                _unused = part_12;
                after = part_13;
                let new_14 = op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &op(world, Op::Add, &own, &text("\n")).await?,
                        &above,
                    )
                    .await?,
                    &after,
                )
                .await?;
                world
                    .set(&item(world, &slots, &Val::Int(2)).await?, "value", new_14)
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_yaml:_RoundTripYAML.dump`
fn round_trip_yaml_dump(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        let stream = locals.take("stream");
        let kw = locals.take("kw");
        call(
            world,
            "hermes_yaml:_move_comments_above_empty_values",
            Args::new([data.clone()]),
        )
        .await?;
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_yaml:_RoundTripYAML"),
                        this.clone(),
                    ]),
                )
                .await?,
                "dump",
                Args::new([data.clone(), stream.clone()])
                    .all_named(&kw, world)
                    .await?,
            )
            .await
    })
}

/// `hermes_yaml:roundtrip_yaml`
fn roundtrip_yaml(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let yaml = call(
            world,
            "hermes_yaml:_RoundTripYAML",
            Args::default().with("typ", text("rt")),
        )
        .await?;
        world
            .set(
                &yaml,
                "Emitter",
                world.look_up("hermes_yaml:_RoundTripEmitter").await?,
            )
            .await?;
        world
            .set(
                &yaml,
                "width",
                world.look_up("hermes_yaml:ROUNDTRIP_YAML_WIDTH").await?,
            )
            .await?;
        world
            .set(
                &yaml,
                "Resolver",
                world.look_up("hermes_yaml:_Yaml11Resolver").await?,
            )
            .await?;
        world.set(&yaml, "preserve_quotes", Val::Bool(true)).await?;
        world.set(&yaml, "allow_unicode", Val::Bool(true)).await?;
        world
            .set(&yaml, "default_flow_style", Val::Bool(false))
            .await?;
        world
            .call(
                &yaml,
                "indent",
                Args::default()
                    .with("mapping", Val::Int(2))
                    .with("sequence", Val::Int(4))
                    .with("offset", Val::Int(2)),
            )
            .await?;
        Ok(yaml.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_yaml:_Yaml11Resolver.processing_version",
        yaml11_resolver_processing_version
    ),
    code!("hermes_yaml:_release_loader", release_loader),
    code!("hermes_yaml:_load", load),
    code!("hermes_yaml:text_load", text_load),
    code!("hermes_yaml:safe_dump", safe_dump),
    code!(
        "hermes_yaml:_RoundTripEmitter.expect_first_flow_mapping_key",
        round_trip_emitter_expect_first_flow_mapping_key
    ),
    code!(
        "hermes_yaml:_move_comments_above_empty_values",
        move_comments_above_empty_values
    ),
    code!("hermes_yaml:_RoundTripYAML.dump", round_trip_yaml_dump),
    code!("hermes_yaml:roundtrip_yaml", roundtrip_yaml),
];
