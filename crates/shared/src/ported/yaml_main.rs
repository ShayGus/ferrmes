//! `ruamel.yaml.main` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `ruamel.yaml.main:YAML.__init__`
fn yaml_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let typ = locals.take("typ");
        let pure = locals.take("pure");
        let output = locals.take("output");
        let plug_ins = locals.take("plug_ins");
        world
            .set(
                &this,
                "typ",
                if typ.is_none() {
                    list(vec![text("rt")])
                } else {
                    if world
                        .is_instance(&typ, &world.name("builtins:list")?)
                        .await?
                    {
                        typ.clone()
                    } else {
                        list(vec![typ.clone()])
                    }
                },
            )
            .await?;
        world.set(&this, "pure", pure.clone()).await?;
        world.set(&this, "_output", output.clone()).await?;
        world.set(&this, "_context_manager", Val::None).await?;
        world.set(&this, "plug_ins", list(vec![])).await?;
        let mut each_1 = Each::of(
            world,
            &op(
                world,
                Op::Add,
                &if plug_ins.is_none() {
                    list(vec![])
                } else {
                    plug_ins.clone()
                },
                &world
                    .call(&this, "official_plug_ins", Args::default())
                    .await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let pu = thing_2;
            let file_name = world
                .call(
                    &pu,
                    "replace",
                    Args::new([world.look_up("os:sep").await?, text(".")]),
                )
                .await?;
            world
                .call(
                    &world.get(&this, "plug_ins").await?,
                    "append",
                    Args::new([call(
                        world,
                        "ruamel.yaml.main:import_module",
                        Args::new([file_name.clone()]),
                    )
                    .await?]),
                )
                .await?;
        }
        world
            .set(
                &this,
                "Resolver",
                world
                    .get(
                        &world.look_up("ruamel.yaml.main:ruamel").await?,
                        "yaml.resolver.VersionedResolver",
                    )
                    .await?,
            )
            .await?;
        world.set(&this, "allow_unicode", Val::Bool(true)).await?;
        world.set(&this, "Reader", Val::None).await?;
        world.set(&this, "Representer", Val::None).await?;
        world.set(&this, "Constructor", Val::None).await?;
        world.set(&this, "Scanner", Val::None).await?;
        world.set(&this, "Serializer", Val::None).await?;
        world.set(&this, "default_flow_style", Val::None).await?;
        world.set(&this, "comment_handling", Val::None).await?;
        let mut typ_found = Val::Int(1);
        let mut setup_rt = Val::Bool(false);
        if contains(world, &world.get(&this, "typ").await?, &text("rt")).await? {
            setup_rt = Val::Bool(true);
        } else if contains(world, &world.get(&this, "typ").await?, &text("safe")).await? {
            world
                .set(
                    &this,
                    "Emitter",
                    if world.is_true(&pure).await?
                        || (world.look_up("ruamel.yaml.main:CEmitter").await?.is_none())
                    {
                        world
                            .get(
                                &world.look_up("ruamel.yaml.main:ruamel").await?,
                                "yaml.emitter.Emitter",
                            )
                            .await?
                    } else {
                        world.look_up("ruamel.yaml.main:CEmitter").await?
                    },
                )
                .await?;
            world
                .set(
                    &this,
                    "Representer",
                    world
                        .get(
                            &world.look_up("ruamel.yaml.main:ruamel").await?,
                            "yaml.representer.SafeRepresenter",
                        )
                        .await?,
                )
                .await?;
            world
                .set(
                    &this,
                    "Parser",
                    if world.is_true(&pure).await?
                        || (world.look_up("ruamel.yaml.main:CParser").await?.is_none())
                    {
                        world
                            .get(
                                &world.look_up("ruamel.yaml.main:ruamel").await?,
                                "yaml.parser.Parser",
                            )
                            .await?
                    } else {
                        world.look_up("ruamel.yaml.main:CParser").await?
                    },
                )
                .await?;
            world
                .set(
                    &this,
                    "Composer",
                    world
                        .get(
                            &world.look_up("ruamel.yaml.main:ruamel").await?,
                            "yaml.composer.Composer",
                        )
                        .await?,
                )
                .await?;
            world
                .set(
                    &this,
                    "Constructor",
                    world
                        .get(
                            &world.look_up("ruamel.yaml.main:ruamel").await?,
                            "yaml.constructor.SafeConstructor",
                        )
                        .await?,
                )
                .await?;
        } else if contains(world, &world.get(&this, "typ").await?, &text("base")).await? {
            world
                .set(
                    &this,
                    "Emitter",
                    world
                        .get(
                            &world.look_up("ruamel.yaml.main:ruamel").await?,
                            "yaml.emitter.Emitter",
                        )
                        .await?,
                )
                .await?;
            world
                .set(
                    &this,
                    "Representer",
                    world
                        .get(
                            &world.look_up("ruamel.yaml.main:ruamel").await?,
                            "yaml.representer.BaseRepresenter",
                        )
                        .await?,
                )
                .await?;
            world
                .set(
                    &this,
                    "Parser",
                    if world.is_true(&pure).await?
                        || (world.look_up("ruamel.yaml.main:CParser").await?.is_none())
                    {
                        world
                            .get(
                                &world.look_up("ruamel.yaml.main:ruamel").await?,
                                "yaml.parser.Parser",
                            )
                            .await?
                    } else {
                        world.look_up("ruamel.yaml.main:CParser").await?
                    },
                )
                .await?;
            world
                .set(
                    &this,
                    "Composer",
                    world
                        .get(
                            &world.look_up("ruamel.yaml.main:ruamel").await?,
                            "yaml.composer.Composer",
                        )
                        .await?,
                )
                .await?;
            world
                .set(
                    &this,
                    "Constructor",
                    world
                        .get(
                            &world.look_up("ruamel.yaml.main:ruamel").await?,
                            "yaml.constructor.BaseConstructor",
                        )
                        .await?,
                )
                .await?;
        } else if contains(world, &world.get(&this, "typ").await?, &text("unsafe")).await? {
            call(world, "warnings:warn", Args::new([text("\nyou should no longer specify 'unsafe'.\nFor **dumping only** use yaml=YAML(typ='full')\n"), world.name("builtins:PendingDeprecationWarning")?]).with("stacklevel", Val::Int(2))).await?;
            world
                .set(
                    &this,
                    "Emitter",
                    if world.is_true(&pure).await?
                        || (world.look_up("ruamel.yaml.main:CEmitter").await?.is_none())
                    {
                        world
                            .get(
                                &world.look_up("ruamel.yaml.main:ruamel").await?,
                                "yaml.emitter.Emitter",
                            )
                            .await?
                    } else {
                        world.look_up("ruamel.yaml.main:CEmitter").await?
                    },
                )
                .await?;
            world
                .set(
                    &this,
                    "Representer",
                    world
                        .get(
                            &world.look_up("ruamel.yaml.main:ruamel").await?,
                            "yaml.representer.Representer",
                        )
                        .await?,
                )
                .await?;
            world
                .set(
                    &this,
                    "Parser",
                    if world.is_true(&pure).await?
                        || (world.look_up("ruamel.yaml.main:CParser").await?.is_none())
                    {
                        world
                            .get(
                                &world.look_up("ruamel.yaml.main:ruamel").await?,
                                "yaml.parser.Parser",
                            )
                            .await?
                    } else {
                        world.look_up("ruamel.yaml.main:CParser").await?
                    },
                )
                .await?;
            world
                .set(
                    &this,
                    "Composer",
                    world
                        .get(
                            &world.look_up("ruamel.yaml.main:ruamel").await?,
                            "yaml.composer.Composer",
                        )
                        .await?,
                )
                .await?;
            world
                .set(
                    &this,
                    "Constructor",
                    world
                        .get(
                            &world.look_up("ruamel.yaml.main:ruamel").await?,
                            "yaml.constructor.Constructor",
                        )
                        .await?,
                )
                .await?;
        } else if contains(world, &world.get(&this, "typ").await?, &text("full")).await? {
            world
                .set(
                    &this,
                    "Emitter",
                    if world.is_true(&pure).await?
                        || (world.look_up("ruamel.yaml.main:CEmitter").await?.is_none())
                    {
                        world
                            .get(
                                &world.look_up("ruamel.yaml.main:ruamel").await?,
                                "yaml.emitter.Emitter",
                            )
                            .await?
                    } else {
                        world.look_up("ruamel.yaml.main:CEmitter").await?
                    },
                )
                .await?;
            world
                .set(
                    &this,
                    "Representer",
                    world
                        .get(
                            &world.look_up("ruamel.yaml.main:ruamel").await?,
                            "yaml.representer.Representer",
                        )
                        .await?,
                )
                .await?;
            world
                .set(
                    &this,
                    "Parser",
                    if world.is_true(&pure).await?
                        || (world.look_up("ruamel.yaml.main:CParser").await?.is_none())
                    {
                        world
                            .get(
                                &world.look_up("ruamel.yaml.main:ruamel").await?,
                                "yaml.parser.Parser",
                            )
                            .await?
                    } else {
                        world.look_up("ruamel.yaml.main:CParser").await?
                    },
                )
                .await?;
        } else if contains(world, &world.get(&this, "typ").await?, &text("rtsc")).await? {
            world
                .set(&this, "default_flow_style", Val::Bool(false))
                .await?;
            world
                .set(
                    &this,
                    "Emitter",
                    world
                        .get(
                            &world.look_up("ruamel.yaml.main:ruamel").await?,
                            "yaml.emitter.RoundTripEmitter",
                        )
                        .await?,
                )
                .await?;
            world
                .set(
                    &this,
                    "Serializer",
                    world
                        .get(
                            &world.look_up("ruamel.yaml.main:ruamel").await?,
                            "yaml.serializer.Serializer",
                        )
                        .await?,
                )
                .await?;
            world
                .set(
                    &this,
                    "Representer",
                    world
                        .get(
                            &world.look_up("ruamel.yaml.main:ruamel").await?,
                            "yaml.representer.RoundTripRepresenter",
                        )
                        .await?,
                )
                .await?;
            world
                .set(
                    &this,
                    "Scanner",
                    world
                        .get(
                            &world.look_up("ruamel.yaml.main:ruamel").await?,
                            "yaml.scanner.RoundTripScannerSC",
                        )
                        .await?,
                )
                .await?;
            world
                .set(
                    &this,
                    "Parser",
                    world
                        .get(
                            &world.look_up("ruamel.yaml.main:ruamel").await?,
                            "yaml.parser.RoundTripParserSC",
                        )
                        .await?,
                )
                .await?;
            world
                .set(
                    &this,
                    "Composer",
                    world
                        .get(
                            &world.look_up("ruamel.yaml.main:ruamel").await?,
                            "yaml.composer.Composer",
                        )
                        .await?,
                )
                .await?;
            world
                .set(
                    &this,
                    "Constructor",
                    world
                        .get(
                            &world.look_up("ruamel.yaml.main:ruamel").await?,
                            "yaml.constructor.RoundTripConstructor",
                        )
                        .await?,
                )
                .await?;
            world
                .set(
                    &this,
                    "comment_handling",
                    world.look_up("ruamel.yaml.main:C_PRE").await?,
                )
                .await?;
        } else {
            setup_rt = Val::Bool(true);
            typ_found = Val::Int(0);
        }
        if world.is_true(&setup_rt).await? {
            world
                .set(&this, "default_flow_style", Val::Bool(false))
                .await?;
            world
                .set(
                    &this,
                    "Emitter",
                    world
                        .get(
                            &world.look_up("ruamel.yaml.main:ruamel").await?,
                            "yaml.emitter.RoundTripEmitter",
                        )
                        .await?,
                )
                .await?;
            world
                .set(
                    &this,
                    "Serializer",
                    world
                        .get(
                            &world.look_up("ruamel.yaml.main:ruamel").await?,
                            "yaml.serializer.Serializer",
                        )
                        .await?,
                )
                .await?;
            world
                .set(
                    &this,
                    "Representer",
                    world
                        .get(
                            &world.look_up("ruamel.yaml.main:ruamel").await?,
                            "yaml.representer.RoundTripRepresenter",
                        )
                        .await?,
                )
                .await?;
            world
                .set(
                    &this,
                    "Scanner",
                    world
                        .get(
                            &world.look_up("ruamel.yaml.main:ruamel").await?,
                            "yaml.scanner.RoundTripScanner",
                        )
                        .await?,
                )
                .await?;
            world
                .set(
                    &this,
                    "Parser",
                    world
                        .get(
                            &world.look_up("ruamel.yaml.main:ruamel").await?,
                            "yaml.parser.RoundTripParser",
                        )
                        .await?,
                )
                .await?;
            world
                .set(
                    &this,
                    "Composer",
                    world
                        .get(
                            &world.look_up("ruamel.yaml.main:ruamel").await?,
                            "yaml.composer.Composer",
                        )
                        .await?,
                )
                .await?;
            world
                .set(
                    &this,
                    "Constructor",
                    world
                        .get(
                            &world.look_up("ruamel.yaml.main:ruamel").await?,
                            "yaml.constructor.RoundTripConstructor",
                        )
                        .await?,
                )
                .await?;
        }
        setup_rt = Val::None;
        world.set(&this, "stream", Val::None).await?;
        world.set(&this, "canonical", Val::None).await?;
        world.set(&this, "old_indent", Val::None).await?;
        world.set(&this, "width", Val::None).await?;
        world.set(&this, "line_break", Val::None).await?;
        world.set(&this, "map_indent", Val::None).await?;
        world.set(&this, "sequence_indent", Val::None).await?;
        world
            .set(&this, "sequence_dash_offset", Val::Int(0))
            .await?;
        world.set(&this, "compact_seq_seq", Val::None).await?;
        world.set(&this, "compact_seq_map", Val::None).await?;
        world
            .set(&this, "sort_base_mapping_type_on_output", Val::None)
            .await?;
        world.set(&this, "top_level_colon_align", Val::None).await?;
        world.set(&this, "prefix_colon", Val::None).await?;
        world.set(&this, "_version", Val::None).await?;
        world.set(&this, "preserve_quotes", Val::None).await?;
        world
            .set(&this, "allow_duplicate_keys", Val::Bool(false))
            .await?;
        world.set(&this, "encoding", text("utf-8")).await?;
        world.set(&this, "explicit_start", Val::None).await?;
        world.set(&this, "explicit_end", Val::None).await?;
        world.set(&this, "_tags", Val::None).await?;
        world.set(&this, "doc_infos", list(vec![])).await?;
        world.set(&this, "default_style", Val::None).await?;
        world
            .set(
                &this,
                "top_level_block_style_scalar_no_indent_error_1_1",
                Val::Bool(false),
            )
            .await?;
        world
            .set(&this, "scalar_after_indicator", Val::None)
            .await?;
        world
            .set(
                &this,
                "brace_single_entry_mapping_in_flow_sequence",
                Val::Bool(false),
            )
            .await?;
        let mut each_3 = Each::of(world, &world.get(&this, "plug_ins").await?).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let module = thing_4;
            if contains(
                world,
                &world.get(&this, "typ").await?,
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([module.clone(), text("typ"), Val::None]),
                )
                .await?,
            )
            .await?
            {
                typ_found = change(world, Op::Add, &typ_found, &Val::Int(1)).await?;
                world
                    .call(&module, "init_typ", Args::new([this.clone()]))
                    .await?;
                break;
            }
        }
        if equal(world, &typ_found, &Val::Int(0)).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:NotImplementedError",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str("typ \"");
                        shown_5 += &shown(world, &world.get(&this, "typ").await?, ' ', "").await?;
                        shown_5.push_str("\" not recognised (need to install plug-in?)");
                        Val::from(shown_5)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:YAML.reader`
fn yaml_reader(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut done_1 = block(async {
            return Ok(Flow::Return(world.get(&this, "_reader").await?));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async {
                    world
                        .set(
                            &this,
                            "_reader",
                            world
                                .call(
                                    &this,
                                    "Reader",
                                    Args::new([Val::None]).with("loader", this.clone()),
                                )
                                .await?,
                        )
                        .await?;
                    return Ok(Flow::Return(world.get(&this, "_reader").await?));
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

/// `ruamel.yaml.main:YAML.scanner`
fn yaml_scanner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut done_1 = block(async {
            return Ok(Flow::Return(world.get(&this, "_scanner").await?));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async {
                    if world.get(&this, "Scanner").await?.is_none() {
                        return Err(error_2.clone());
                    }
                    world
                        .set(
                            &this,
                            "_scanner",
                            world
                                .call(
                                    &this,
                                    "Scanner",
                                    Args::default().with("loader", this.clone()),
                                )
                                .await?,
                        )
                        .await?;
                    return Ok(Flow::Return(world.get(&this, "_scanner").await?));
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

/// `ruamel.yaml.main:YAML.parser`
fn yaml_parser(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let attr = op(
            world,
            Op::Add,
            &text("_"),
            &world
                .get(
                    &call(world, "sys:_getframe", Args::default()).await?,
                    "f_code.co_name",
                )
                .await?,
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([this.clone(), attr.clone()]),
                )
                .await?,
            )
            .await?)
        {
            if !is_same(
                &world.get(&this, "Parser").await?,
                &world.look_up("ruamel.yaml.main:CParser").await?,
            ) {
                call(
                    world,
                    "builtins:setattr",
                    Args::new([
                        this.clone(),
                        attr.clone(),
                        world
                            .call(
                                &this,
                                "Parser",
                                Args::default().with("loader", this.clone()),
                            )
                            .await?,
                    ]),
                )
                .await?;
            } else if call(
                world,
                "builtins:getattr",
                Args::new([this.clone(), text("_stream"), Val::None]),
            )
            .await?
            .is_none()
            {
                return Ok(Val::None);
            } else {
                call(
                    world,
                    "builtins:setattr",
                    Args::new([
                        this.clone(),
                        attr.clone(),
                        call(
                            world,
                            "ruamel.yaml.main:CParser",
                            Args::new([world.get(&this, "_stream").await?]),
                        )
                        .await?,
                    ]),
                )
                .await?;
            }
        }
        call(
            world,
            "builtins:getattr",
            Args::new([this.clone(), attr.clone()]),
        )
        .await
    })
}

/// `ruamel.yaml.main:YAML.composer`
fn yaml_composer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let attr = op(
            world,
            Op::Add,
            &text("_"),
            &world
                .get(
                    &call(world, "sys:_getframe", Args::default()).await?,
                    "f_code.co_name",
                )
                .await?,
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([this.clone(), attr.clone()]),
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
                    attr.clone(),
                    world
                        .call(
                            &this,
                            "Composer",
                            Args::default().with("loader", this.clone()),
                        )
                        .await?,
                ]),
            )
            .await?;
        }
        call(
            world,
            "builtins:getattr",
            Args::new([this.clone(), attr.clone()]),
        )
        .await
    })
}

/// `ruamel.yaml.main:YAML.constructor`
fn yaml_constructor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let attr = op(
            world,
            Op::Add,
            &text("_"),
            &world
                .get(
                    &call(world, "sys:_getframe", Args::default()).await?,
                    "f_code.co_name",
                )
                .await?,
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([this.clone(), attr.clone()]),
                )
                .await?,
            )
            .await?)
        {
            if world.get(&this, "Constructor").await?.is_none() {
                if contains(world, &world.get(&this, "typ").await?, &text("full")).await? {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "ruamel.yaml.main:YAMLError",
                            Args::new([text(
                                "\nyou can only use yaml=YAML(typ='full') for dumping\n",
                            )]),
                        )
                        .await?,
                    )
                    .await);
                }
            }
            let cnst = world
                .call(
                    &this,
                    "Constructor",
                    Args::default()
                        .with(
                            "preserve_quotes",
                            world.get(&this, "preserve_quotes").await?,
                        )
                        .with("loader", this.clone()),
                )
                .await?;
            world
                .set(
                    &cnst,
                    "allow_duplicate_keys",
                    world.get(&this, "allow_duplicate_keys").await?,
                )
                .await?;
            call(
                world,
                "builtins:setattr",
                Args::new([this.clone(), attr.clone(), cnst.clone()]),
            )
            .await?;
        }
        call(
            world,
            "builtins:getattr",
            Args::new([this.clone(), attr.clone()]),
        )
        .await
    })
}

/// `ruamel.yaml.main:YAML.resolver`
fn yaml_resolver(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut rslvr = Val::None;
        let mut done_1 = block(async {
            rslvr = world.get(&this, "_resolver").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async {
                    rslvr = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        if rslvr.is_none()
            || (!equal(
                world,
                &world.get(&rslvr, "_loader_version").await?,
                &world.get(&this, "version").await?,
            )
            .await?)
        {
            let value_3 = world
                .call(
                    &this,
                    "Resolver",
                    Args::default()
                        .with("version", world.get(&this, "version").await?)
                        .with("loader", this.clone()),
                )
                .await?;
            rslvr = value_3.clone();
            world.set(&this, "_resolver", value_3.clone()).await?;
        }
        Ok(rslvr.clone())
    })
}

/// `ruamel.yaml.main:YAML.emitter`
fn yaml_emitter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let attr = op(
            world,
            Op::Add,
            &text("_"),
            &world
                .get(
                    &call(world, "sys:_getframe", Args::default()).await?,
                    "f_code.co_name",
                )
                .await?,
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([this.clone(), attr.clone()]),
                )
                .await?,
            )
            .await?)
        {
            if !is_same(
                &world.get(&this, "Emitter").await?,
                &world.look_up("ruamel.yaml.main:CEmitter").await?,
            ) {
                let emitter = world
                    .call(
                        &this,
                        "Emitter",
                        Args::new([Val::None])
                            .with("canonical", world.get(&this, "canonical").await?)
                            .with("indent", world.get(&this, "old_indent").await?)
                            .with("width", world.get(&this, "width").await?)
                            .with("allow_unicode", world.get(&this, "allow_unicode").await?)
                            .with("line_break", world.get(&this, "line_break").await?)
                            .with("prefix_colon", world.get(&this, "prefix_colon").await?)
                            .with(
                                "brace_single_entry_mapping_in_flow_sequence",
                                world
                                    .get(&this, "brace_single_entry_mapping_in_flow_sequence")
                                    .await?,
                            )
                            .with("dumper", this.clone()),
                    )
                    .await?;
                call(
                    world,
                    "builtins:setattr",
                    Args::new([this.clone(), attr.clone(), emitter.clone()]),
                )
                .await?;
                if !world.get(&this, "map_indent").await?.is_none() {
                    world
                        .set(
                            &emitter,
                            "best_map_indent",
                            world.get(&this, "map_indent").await?,
                        )
                        .await?;
                }
                if !world.get(&this, "sequence_indent").await?.is_none() {
                    world
                        .set(
                            &emitter,
                            "best_sequence_indent",
                            world.get(&this, "sequence_indent").await?,
                        )
                        .await?;
                }
                if !world.get(&this, "sequence_dash_offset").await?.is_none() {
                    world
                        .set(
                            &emitter,
                            "sequence_dash_offset",
                            world.get(&this, "sequence_dash_offset").await?,
                        )
                        .await?;
                }
                if !world.get(&this, "compact_seq_seq").await?.is_none() {
                    world
                        .set(
                            &emitter,
                            "compact_seq_seq",
                            world.get(&this, "compact_seq_seq").await?,
                        )
                        .await?;
                }
                if !world.get(&this, "compact_seq_map").await?.is_none() {
                    world
                        .set(
                            &emitter,
                            "compact_seq_map",
                            world.get(&this, "compact_seq_map").await?,
                        )
                        .await?;
                }
            } else {
                if call(
                    world,
                    "builtins:getattr",
                    Args::new([this.clone(), text("_stream"), Val::None]),
                )
                .await?
                .is_none()
                {
                    return Ok(Val::None);
                }
                return Ok(Val::None);
            }
        }
        call(
            world,
            "builtins:getattr",
            Args::new([this.clone(), attr.clone()]),
        )
        .await
    })
}

/// `ruamel.yaml.main:YAML.serializer`
fn yaml_serializer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let attr = op(
            world,
            Op::Add,
            &text("_"),
            &world
                .get(
                    &call(world, "sys:_getframe", Args::default()).await?,
                    "f_code.co_name",
                )
                .await?,
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([this.clone(), attr.clone()]),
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
                    attr.clone(),
                    world
                        .call(
                            &this,
                            "Serializer",
                            Args::default()
                                .with("encoding", world.get(&this, "encoding").await?)
                                .with("explicit_start", world.get(&this, "explicit_start").await?)
                                .with("explicit_end", world.get(&this, "explicit_end").await?)
                                .with("version", world.get(&this, "version").await?)
                                .with("tags", world.get(&this, "tags").await?)
                                .with("dumper", this.clone()),
                        )
                        .await?,
                ]),
            )
            .await?;
        }
        call(
            world,
            "builtins:getattr",
            Args::new([this.clone(), attr.clone()]),
        )
        .await
    })
}

/// `ruamel.yaml.main:YAML.representer`
fn yaml_representer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let attr = op(
            world,
            Op::Add,
            &text("_"),
            &world
                .get(
                    &call(world, "sys:_getframe", Args::default()).await?,
                    "f_code.co_name",
                )
                .await?,
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([this.clone(), attr.clone()]),
                )
                .await?,
            )
            .await?)
        {
            let repres = world
                .call(
                    &this,
                    "Representer",
                    Args::default()
                        .with("default_style", world.get(&this, "default_style").await?)
                        .with(
                            "default_flow_style",
                            world.get(&this, "default_flow_style").await?,
                        )
                        .with("dumper", this.clone()),
                )
                .await?;
            if !world
                .get(&this, "sort_base_mapping_type_on_output")
                .await?
                .is_none()
            {
                world
                    .set(
                        &repres,
                        "sort_base_mapping_type_on_output",
                        world.get(&this, "sort_base_mapping_type_on_output").await?,
                    )
                    .await?;
            }
            call(
                world,
                "builtins:setattr",
                Args::new([this.clone(), attr.clone(), repres.clone()]),
            )
            .await?;
        }
        call(
            world,
            "builtins:getattr",
            Args::new([this.clone(), attr.clone()]),
        )
        .await
    })
}

/// `ruamel.yaml.main:YAML.scan`
fn yaml_scan(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let stream = locals.take("stream");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([stream.clone(), text("read")]),
                )
                .await?,
            )
            .await?)
            && world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([stream.clone(), text("open")]),
                    )
                    .await?,
                )
                .await?
        {
            let scope_1 = world.call(&stream, "open", Args::new([text("rb")])).await?;
            let entered_3 = enter(world, &scope_1).await?;
            let done_2 = block(async {
                let fp = entered_3;
                return Ok(Flow::Return(
                    world.call(&this, "scan", Args::new([fp.clone()])).await?,
                ));
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        world
            .call(
                &world.get(&this, "doc_infos").await?,
                "append",
                Args::new([call(
                    world,
                    "ruamel.yaml.main:DocInfo",
                    Args::default().with(
                        "requested_version",
                        call(
                            world,
                            "ruamel.yaml.main:version",
                            Args::new([world.get(&this, "version").await?]),
                        )
                        .await?,
                    ),
                )
                .await?]),
            )
            .await?;
        world.set(&this, "tags", NewDict::default().done()).await?;
        let [part_4, part_5] = unpack(
            world,
            &world
                .call(&this, "get_constructor_parser", Args::new([stream.clone()]))
                .await?,
        )
        .await?;
        let _unused = part_4;
        let parser = part_5;
        let done_6 = block(async {
            while world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "scanner").await?,
                            "check_token",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
            {
                locals
                    .give(
                        world
                            .call(
                                &world.get(&this, "scanner").await?,
                                "get_token",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        block(async {
            world.call(&parser, "dispose", Args::default()).await?;
            let mut each_8 =
                Each::of(world, &Val::tuple([text("reader"), text("scanner")])).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let comp = thing_9;
                let mut done_10 = block(async {
                    world
                        .call(
                            &call(
                                world,
                                "builtins:getattr",
                                Args::new([
                                    call(
                                        world,
                                        "builtins:getattr",
                                        Args::new([
                                            this.clone(),
                                            op(world, Op::Add, &text("_"), &comp).await?,
                                        ]),
                                    )
                                    .await?,
                                    {
                                        let mut shown_11 = String::new();
                                        shown_11.push_str("reset_");
                                        shown_11 += &shown(world, &comp, ' ', "").await?;
                                        Val::from(shown_11)
                                    },
                                ]),
                            )
                            .await?,
                            "__call__",
                            Args::default(),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_12) = &done_10 {
                    let error_12 = error_12.clone();
                    if takes(world, &error_12, &world.name("builtins:AttributeError")?).await? {
                        done_10 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                done_10?;
            }
            Ok(Flow::Next)
        })
        .await?;
        done_6?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:YAML.parse`
fn yaml_parse(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let stream = locals.take("stream");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([stream.clone(), text("read")]),
                )
                .await?,
            )
            .await?)
            && world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([stream.clone(), text("open")]),
                    )
                    .await?,
                )
                .await?
        {
            let scope_1 = world.call(&stream, "open", Args::new([text("rb")])).await?;
            let entered_3 = enter(world, &scope_1).await?;
            let done_2 = block(async {
                let fp = entered_3;
                return Ok(Flow::Return(
                    world.call(&this, "parse", Args::new([fp.clone()])).await?,
                ));
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        world
            .call(
                &world.get(&this, "doc_infos").await?,
                "append",
                Args::new([call(
                    world,
                    "ruamel.yaml.main:DocInfo",
                    Args::default().with(
                        "requested_version",
                        call(
                            world,
                            "ruamel.yaml.main:version",
                            Args::new([world.get(&this, "version").await?]),
                        )
                        .await?,
                    ),
                )
                .await?]),
            )
            .await?;
        world.set(&this, "tags", NewDict::default().done()).await?;
        let [part_4, part_5] = unpack(
            world,
            &world
                .call(&this, "get_constructor_parser", Args::new([stream.clone()]))
                .await?,
        )
        .await?;
        let _unused = part_4;
        let parser = part_5;
        let done_6 = block(async {
            while world
                .is_true(&world.call(&parser, "check_event", Args::default()).await?)
                .await?
            {
                locals
                    .give(world.call(&parser, "get_event", Args::default()).await?)
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        block(async {
            world.call(&parser, "dispose", Args::default()).await?;
            let mut each_8 =
                Each::of(world, &Val::tuple([text("reader"), text("scanner")])).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let comp = thing_9;
                let mut done_10 = block(async {
                    world
                        .call(
                            &call(
                                world,
                                "builtins:getattr",
                                Args::new([
                                    call(
                                        world,
                                        "builtins:getattr",
                                        Args::new([
                                            this.clone(),
                                            op(world, Op::Add, &text("_"), &comp).await?,
                                        ]),
                                    )
                                    .await?,
                                    {
                                        let mut shown_11 = String::new();
                                        shown_11.push_str("reset_");
                                        shown_11 += &shown(world, &comp, ' ', "").await?;
                                        Val::from(shown_11)
                                    },
                                ]),
                            )
                            .await?,
                            "__call__",
                            Args::default(),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_12) = &done_10 {
                    let error_12 = error_12.clone();
                    if takes(world, &error_12, &world.name("builtins:AttributeError")?).await? {
                        done_10 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                done_10?;
            }
            Ok(Flow::Next)
        })
        .await?;
        done_6?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:YAML.compose`
fn yaml_compose(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let stream = locals.take("stream");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([stream.clone(), text("read")]),
                )
                .await?,
            )
            .await?)
            && world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([stream.clone(), text("open")]),
                    )
                    .await?,
                )
                .await?
        {
            let scope_1 = world.call(&stream, "open", Args::new([text("rb")])).await?;
            let entered_3 = enter(world, &scope_1).await?;
            let done_2 = block(async {
                let fp = entered_3;
                return Ok(Flow::Return(
                    world
                        .call(&this, "compose", Args::new([fp.clone()]))
                        .await?,
                ));
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        world
            .call(
                &world.get(&this, "doc_infos").await?,
                "append",
                Args::new([call(
                    world,
                    "ruamel.yaml.main:DocInfo",
                    Args::default().with(
                        "requested_version",
                        call(
                            world,
                            "ruamel.yaml.main:version",
                            Args::new([world.get(&this, "version").await?]),
                        )
                        .await?,
                    ),
                )
                .await?]),
            )
            .await?;
        world.set(&this, "tags", NewDict::default().done()).await?;
        let [part_4, part_5] = unpack(
            world,
            &world
                .call(&this, "get_constructor_parser", Args::new([stream.clone()]))
                .await?,
        )
        .await?;
        let constructor = part_4;
        let parser = part_5;
        let done_6 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.get(&constructor, "composer").await?,
                        "get_single_node",
                        Args::default(),
                    )
                    .await?,
            ));
        })
        .await;
        block(async {
            world.call(&parser, "dispose", Args::default()).await?;
            let mut each_8 =
                Each::of(world, &Val::tuple([text("reader"), text("scanner")])).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let comp = thing_9;
                let mut done_10 = block(async {
                    world
                        .call(
                            &call(
                                world,
                                "builtins:getattr",
                                Args::new([
                                    call(
                                        world,
                                        "builtins:getattr",
                                        Args::new([
                                            this.clone(),
                                            op(world, Op::Add, &text("_"), &comp).await?,
                                        ]),
                                    )
                                    .await?,
                                    {
                                        let mut shown_11 = String::new();
                                        shown_11.push_str("reset_");
                                        shown_11 += &shown(world, &comp, ' ', "").await?;
                                        Val::from(shown_11)
                                    },
                                ]),
                            )
                            .await?,
                            "__call__",
                            Args::default(),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_12) = &done_10 {
                    let error_12 = error_12.clone();
                    if takes(world, &error_12, &world.name("builtins:AttributeError")?).await? {
                        done_10 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                done_10?;
            }
            Ok(Flow::Next)
        })
        .await?;
        match done_6? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:YAML.compose_all`
fn yaml_compose_all(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let stream = locals.take("stream");
        world
            .call(
                &world.get(&this, "doc_infos").await?,
                "append",
                Args::new([call(
                    world,
                    "ruamel.yaml.main:DocInfo",
                    Args::default().with(
                        "requested_version",
                        call(
                            world,
                            "ruamel.yaml.main:version",
                            Args::new([world.get(&this, "version").await?]),
                        )
                        .await?,
                    ),
                )
                .await?]),
            )
            .await?;
        world.set(&this, "tags", NewDict::default().done()).await?;
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(&this, "get_constructor_parser", Args::new([stream.clone()]))
                .await?,
        )
        .await?;
        let constructor = part_1;
        let parser = part_2;
        let done_3 = block(async {
            while world
                .is_true(
                    &world
                        .call(
                            &world.get(&constructor, "composer").await?,
                            "check_node",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
            {
                locals
                    .give(
                        world
                            .call(
                                &world.get(&constructor, "composer").await?,
                                "get_node",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        block(async {
            world.call(&parser, "dispose", Args::default()).await?;
            let mut each_5 =
                Each::of(world, &Val::tuple([text("reader"), text("scanner")])).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let comp = thing_6;
                let mut done_7 = block(async {
                    world
                        .call(
                            &call(
                                world,
                                "builtins:getattr",
                                Args::new([
                                    call(
                                        world,
                                        "builtins:getattr",
                                        Args::new([
                                            this.clone(),
                                            op(world, Op::Add, &text("_"), &comp).await?,
                                        ]),
                                    )
                                    .await?,
                                    {
                                        let mut shown_8 = String::new();
                                        shown_8.push_str("reset_");
                                        shown_8 += &shown(world, &comp, ' ', "").await?;
                                        Val::from(shown_8)
                                    },
                                ]),
                            )
                            .await?,
                            "__call__",
                            Args::default(),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_9) = &done_7 {
                    let error_9 = error_9.clone();
                    if takes(world, &error_9, &world.name("builtins:AttributeError")?).await? {
                        done_7 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                done_7?;
            }
            Ok(Flow::Next)
        })
        .await?;
        done_3?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:YAML.load`
fn yaml_load(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let stream = locals.take("stream");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([stream.clone(), text("read")]),
                )
                .await?,
            )
            .await?)
            && world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([stream.clone(), text("open")]),
                    )
                    .await?,
                )
                .await?
        {
            let scope_1 = world.call(&stream, "open", Args::new([text("rb")])).await?;
            let entered_3 = enter(world, &scope_1).await?;
            let done_2 = block(async {
                let fp = entered_3;
                return Ok(Flow::Return(
                    world.call(&this, "load", Args::new([fp.clone()])).await?,
                ));
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        world
            .call(
                &world.get(&this, "doc_infos").await?,
                "append",
                Args::new([call(
                    world,
                    "ruamel.yaml.main:DocInfo",
                    Args::default().with(
                        "requested_version",
                        call(
                            world,
                            "ruamel.yaml.main:version",
                            Args::new([world.get(&this, "version").await?]),
                        )
                        .await?,
                    ),
                )
                .await?]),
            )
            .await?;
        world.set(&this, "tags", NewDict::default().done()).await?;
        let [part_4, part_5] = unpack(
            world,
            &world
                .call(&this, "get_constructor_parser", Args::new([stream.clone()]))
                .await?,
        )
        .await?;
        let constructor = part_4;
        let parser = part_5;
        let done_6 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&constructor, "get_single_data", Args::default())
                    .await?,
            ));
        })
        .await;
        block(async {
            world.call(&parser, "dispose", Args::default()).await?;
            let mut each_8 =
                Each::of(world, &Val::tuple([text("reader"), text("scanner")])).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let comp = thing_9;
                let mut done_10 = block(async {
                    world
                        .call(
                            &call(
                                world,
                                "builtins:getattr",
                                Args::new([
                                    call(
                                        world,
                                        "builtins:getattr",
                                        Args::new([
                                            this.clone(),
                                            op(world, Op::Add, &text("_"), &comp).await?,
                                        ]),
                                    )
                                    .await?,
                                    {
                                        let mut shown_11 = String::new();
                                        shown_11.push_str("reset_");
                                        shown_11 += &shown(world, &comp, ' ', "").await?;
                                        Val::from(shown_11)
                                    },
                                ]),
                            )
                            .await?,
                            "__call__",
                            Args::default(),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_12) = &done_10 {
                    let error_12 = error_12.clone();
                    if takes(world, &error_12, &world.name("builtins:AttributeError")?).await? {
                        done_10 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                done_10?;
            }
            Ok(Flow::Next)
        })
        .await?;
        match done_6? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:YAML.load_all`
fn yaml_load_all(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let stream = locals.take("stream");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([stream.clone(), text("read")]),
                )
                .await?,
            )
            .await?)
            && world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([stream.clone(), text("open")]),
                    )
                    .await?,
                )
                .await?
        {
            let scope_1 = world.call(&stream, "open", Args::new([text("r")])).await?;
            let entered_3 = enter(world, &scope_1).await?;
            let done_2 = block(async {
                let fp = entered_3;
                let mut each_4 = Each::of(
                    world,
                    &world
                        .call(&this, "load_all", Args::new([fp.clone()]))
                        .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let d = thing_5;
                    locals.give(d.clone()).await?;
                }
                return Ok(Flow::Return(Val::None));
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        world
            .call(
                &world.get(&this, "doc_infos").await?,
                "append",
                Args::new([call(
                    world,
                    "ruamel.yaml.main:DocInfo",
                    Args::default().with(
                        "requested_version",
                        call(
                            world,
                            "ruamel.yaml.main:version",
                            Args::new([world.get(&this, "version").await?]),
                        )
                        .await?,
                    ),
                )
                .await?]),
            )
            .await?;
        world.set(&this, "tags", NewDict::default().done()).await?;
        let [part_6, part_7] = unpack(
            world,
            &world
                .call(&this, "get_constructor_parser", Args::new([stream.clone()]))
                .await?,
        )
        .await?;
        let constructor = part_6;
        let parser = part_7;
        let done_8 = block(async {
            while world
                .is_true(
                    &world
                        .call(&constructor, "check_data", Args::default())
                        .await?,
                )
                .await?
            {
                locals
                    .give(
                        world
                            .call(&constructor, "get_data", Args::default())
                            .await?,
                    )
                    .await?;
                world
                    .call(
                        &world.get(&this, "doc_infos").await?,
                        "append",
                        Args::new([call(
                            world,
                            "ruamel.yaml.main:DocInfo",
                            Args::default().with(
                                "requested_version",
                                call(
                                    world,
                                    "ruamel.yaml.main:version",
                                    Args::new([world.get(&this, "version").await?]),
                                )
                                .await?,
                            ),
                        )
                        .await?]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        block(async {
            world.call(&parser, "dispose", Args::default()).await?;
            let mut each_10 =
                Each::of(world, &Val::tuple([text("reader"), text("scanner")])).await?;
            while let Some(thing_11) = each_10.next(world).await? {
                let comp = thing_11;
                let mut done_12 = block(async {
                    world
                        .call(
                            &call(
                                world,
                                "builtins:getattr",
                                Args::new([
                                    call(
                                        world,
                                        "builtins:getattr",
                                        Args::new([
                                            this.clone(),
                                            op(world, Op::Add, &text("_"), &comp).await?,
                                        ]),
                                    )
                                    .await?,
                                    {
                                        let mut shown_13 = String::new();
                                        shown_13.push_str("reset_");
                                        shown_13 += &shown(world, &comp, ' ', "").await?;
                                        Val::from(shown_13)
                                    },
                                ]),
                            )
                            .await?,
                            "__call__",
                            Args::default(),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_14) = &done_12 {
                    let error_14 = error_14.clone();
                    if takes(world, &error_14, &world.name("builtins:AttributeError")?).await? {
                        done_12 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                done_12?;
            }
            Ok(Flow::Next)
        })
        .await?;
        done_8?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:YAML.get_constructor_parser`
fn yaml_get_constructor_parser(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let stream = locals.take("stream");
        if world.get(&this, "Constructor").await?.is_none() {
            if contains(world, &world.get(&this, "typ").await?, &text("full")).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "ruamel.yaml.main:YAMLError",
                        Args::new([text(
                            "\nyou can only use yaml=YAML(typ='full') for dumping\n",
                        )]),
                    )
                    .await?,
                )
                .await);
            }
        }
        if !is_same(
            &world.get(&this, "Parser").await?,
            &world.look_up("ruamel.yaml.main:CParser").await?,
        ) {
            if world.get(&this, "Reader").await?.is_none() {
                world
                    .set(
                        &this,
                        "Reader",
                        world
                            .get(
                                &world.look_up("ruamel.yaml.main:ruamel").await?,
                                "yaml.reader.Reader",
                            )
                            .await?,
                    )
                    .await?;
            }
            if world.get(&this, "Scanner").await?.is_none() {
                world
                    .set(
                        &this,
                        "Scanner",
                        world
                            .get(
                                &world.look_up("ruamel.yaml.main:ruamel").await?,
                                "yaml.scanner.Scanner",
                            )
                            .await?,
                    )
                    .await?;
            }
            let new_1 = stream.clone();
            world
                .set(&world.get(&this, "reader").await?, "stream", new_1)
                .await?;
        } else if !world.get(&this, "Reader").await?.is_none() {
            if world.get(&this, "Scanner").await?.is_none() {
                world
                    .set(
                        &this,
                        "Scanner",
                        world
                            .get(
                                &world.look_up("ruamel.yaml.main:ruamel").await?,
                                "yaml.scanner.Scanner",
                            )
                            .await?,
                    )
                    .await?;
            }
            world
                .set(
                    &this,
                    "Parser",
                    world
                        .get(
                            &world.look_up("ruamel.yaml.main:ruamel").await?,
                            "yaml.parser.Parser",
                        )
                        .await?,
                )
                .await?;
            let new_2 = stream.clone();
            world
                .set(&world.get(&this, "reader").await?, "stream", new_2)
                .await?;
        } else if !world.get(&this, "Scanner").await?.is_none() {
            if world.get(&this, "Reader").await?.is_none() {
                world
                    .set(
                        &this,
                        "Reader",
                        world
                            .get(
                                &world.look_up("ruamel.yaml.main:ruamel").await?,
                                "yaml.reader.Reader",
                            )
                            .await?,
                    )
                    .await?;
            }
            world
                .set(
                    &this,
                    "Parser",
                    world
                        .get(
                            &world.look_up("ruamel.yaml.main:ruamel").await?,
                            "yaml.parser.Parser",
                        )
                        .await?,
                )
                .await?;
            let new_3 = stream.clone();
            world
                .set(&world.get(&this, "reader").await?, "stream", new_3)
                .await?;
        } else {
            let _rslvr = world.get(&this, "Resolver").await?;
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ImportError",
                    Args::new([text("No module named _ruamel_yaml")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::tuple([
            world.get(&this, "constructor").await?,
            world.get(&this, "parser").await?,
        ]))
    })
}

/// `ruamel.yaml.main:YAML.emit`
fn yaml_emit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let events = locals.take("events");
        let stream = locals.take("stream");
        let mut _unused = Val::None;
        let [part_1, part_2, part_3] = unpack(
            world,
            &world
                .call(
                    &this,
                    "get_serializer_representer_emitter",
                    Args::new([stream.clone(), Val::None]),
                )
                .await?,
        )
        .await?;
        _unused = part_1;
        _unused = part_2;
        let emitter = part_3;
        let done_4 = block(async {
            let mut each_5 = Each::of(world, &events).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let event = thing_6;
                world
                    .call(&emitter, "emit", Args::new([event.clone()]))
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        block(async {
            let mut done_8 = block(async {
                world.call(&emitter, "dispose", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_9) = &done_8 {
                let error_9 = error_9.clone();
                if takes(world, &error_9, &world.name("builtins:AttributeError")?).await? {
                    done_8 = block(async {
                        return Err(error_9.clone());
                    })
                    .await;
                }
            }
            done_8?;
            Ok(Flow::Next)
        })
        .await?;
        done_4?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:YAML.serialize`
fn yaml_serialize(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let stream = locals.take("stream");
        world
            .call(
                &this,
                "serialize_all",
                Args::new([list(vec![node.clone()]), stream.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:YAML.serialize_all`
fn yaml_serialize_all(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let nodes = locals.take("nodes");
        let stream = locals.take("stream");
        let [part_1, part_2, part_3] = unpack(
            world,
            &world
                .call(
                    &this,
                    "get_serializer_representer_emitter",
                    Args::new([stream.clone(), Val::None]),
                )
                .await?,
        )
        .await?;
        let serializer = part_1;
        let _unused = part_2;
        let emitter = part_3;
        let done_4 = block(async {
            world.call(&serializer, "open", Args::default()).await?;
            let mut each_5 = Each::of(world, &nodes).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let node = thing_6;
                world
                    .call(&serializer, "serialize", Args::new([node.clone()]))
                    .await?;
            }
            world.call(&serializer, "close", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        block(async {
            let mut done_8 = block(async {
                world.call(&emitter, "dispose", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_9) = &done_8 {
                let error_9 = error_9.clone();
                if takes(world, &error_9, &world.name("builtins:AttributeError")?).await? {
                    done_8 = block(async {
                        return Err(error_9.clone());
                    })
                    .await;
                }
            }
            done_8?;
            Ok(Flow::Next)
        })
        .await?;
        done_4?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:YAML.dump`
fn yaml_dump(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        let stream = locals.take("stream");
        let transform = locals.take("transform");
        if world
            .is_true(&world.get(&this, "_context_manager").await?)
            .await?
        {
            if !(world.is_true(&world.get(&this, "_output").await?).await?) {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:TypeError",
                        Args::new([text(
                            "Missing output stream while dumping from context manager",
                        )]),
                    )
                    .await?,
                )
                .await);
            }
            if !transform.is_none() {
                let x = world.get(&this, "__class__.__name__").await?;
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:TypeError",
                        Args::new([{
                            let mut shown_1 = String::new();
                            shown_1 += &shown(world, &x, ' ', "").await?;
                            shown_1.push_str(
                                ".dump() in the context manager cannot have transform keyword",
                            );
                            Val::from(shown_1)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            world
                .call(
                    &world.get(&this, "_context_manager").await?,
                    "dump",
                    Args::new([data.clone()]),
                )
                .await?;
        } else {
            if stream.is_none() {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:TypeError",
                        Args::new([text(
                            "Need a stream argument when not dumping from context manager",
                        )]),
                    )
                    .await?,
                )
                .await);
            }
            return world
                .call(
                    &this,
                    "dump_all",
                    Args::new([list(vec![data.clone()]), stream.clone()])
                        .with("transform", transform.clone()),
                )
                .await;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:YAML.dump_all`
fn yaml_dump_all(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let documents = locals.take("documents");
        let stream = locals.take("stream");
        let transform = locals.take("transform");
        if world
            .is_true(&world.get(&this, "_context_manager").await?)
            .await?
        {
            return Err(raised(world, &world.name("builtins:NotImplementedError")?).await);
        }
        world.set(&this, "_output", stream.clone()).await?;
        world
            .set(
                &this,
                "_context_manager",
                call(
                    world,
                    "ruamel.yaml.main:YAMLContextManager",
                    Args::new([this.clone()]).with("transform", transform.clone()),
                )
                .await?,
            )
            .await?;
        let mut each_1 = Each::of(world, &documents).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let data = thing_2;
            world
                .call(
                    &world.get(&this, "_context_manager").await?,
                    "dump",
                    Args::new([data.clone()]),
                )
                .await?;
        }
        world
            .call(
                &world.get(&this, "_context_manager").await?,
                "teardown_output",
                Args::default(),
            )
            .await?;
        world.set(&this, "_output", Val::None).await?;
        world.set(&this, "_context_manager", Val::None).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:YAML.Xdump_all`
fn yaml_xdump_all(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let documents = locals.take("documents");
        let mut stream = locals.take("stream");
        let transform = locals.take("transform");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([stream.clone(), text("write")]),
                )
                .await?,
            )
            .await?)
            && world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([stream.clone(), text("open")]),
                    )
                    .await?,
                )
                .await?
        {
            let scope_1 = world.call(&stream, "open", Args::new([text("w")])).await?;
            let entered_3 = enter(world, &scope_1).await?;
            let done_2 = block(async {
                let fp = entered_3;
                return Ok(Flow::Return(
                    world
                        .call(
                            &this,
                            "dump_all",
                            Args::new([documents.clone(), fp.clone()])
                                .with("transform", transform.clone()),
                        )
                        .await?,
                ));
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        let mut tlca = Val::None;
        if matches!(
            world.get(&this, "top_level_colon_align").await?,
            Val::Bool(true)
        ) {
            tlca = call(
                world,
                "builtins:max",
                Args::new([list({
                    let mut all_4 = Vec::new();
                    let mut each_5 =
                        Each::of(world, &item(world, &documents, &Val::Int(0)).await?).await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let x = thing_6;
                        all_4.push(
                            call(
                                world,
                                "builtins:len",
                                Args::new([
                                    call(world, "builtins:str", Args::new([x.clone()])).await?
                                ]),
                            )
                            .await?,
                        );
                    }
                    all_4
                })]),
            )
            .await?;
        } else {
            tlca = world.get(&this, "top_level_colon_align").await?;
        }
        let mut fstream = Val::None;
        if !transform.is_none() {
            fstream = stream.clone();
            if world.get(&this, "encoding").await?.is_none() {
                stream = call(world, "ruamel.yaml.main:StringIO", Args::default()).await?;
            } else {
                stream = call(world, "ruamel.yaml.main:BytesIO", Args::default()).await?;
            }
        }
        let [part_7, part_8, part_9] = unpack(
            world,
            &world
                .call(
                    &this,
                    "get_serializer_representer_emitter",
                    Args::new([stream.clone(), tlca.clone()]),
                )
                .await?,
        )
        .await?;
        let _serializer = part_7;
        let _representer = part_8;
        let _emitter = part_9;
        let done_10 = block(async {
            world
                .call(
                    &world.get(&this, "serializer").await?,
                    "open",
                    Args::default(),
                )
                .await?;
            let mut each_11 = Each::of(world, &documents).await?;
            while let Some(thing_12) = each_11.next(world).await? {
                let data = thing_12;
                let mut done_13 = block(async {
                    world
                        .call(
                            &world.get(&this, "representer").await?,
                            "represent",
                            Args::new([data.clone()]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_14) = &done_13 {
                    let error_14 = error_14.clone();
                    if takes(world, &error_14, &world.name("builtins:AttributeError")?).await? {
                        done_13 = block(async {
                            return Err(error_14.clone());
                        })
                        .await;
                    }
                }
                done_13?;
            }
            world
                .call(
                    &world.get(&this, "serializer").await?,
                    "close",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        block(async {
            let mut done_16 = block(async {
                world
                    .call(
                        &world.get(&this, "emitter").await?,
                        "dispose",
                        Args::default(),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_17) = &done_16 {
                let error_17 = error_17.clone();
                if takes(world, &error_17, &world.name("builtins:AttributeError")?).await? {
                    done_16 = block(async {
                        return Err(error_17.clone());
                    })
                    .await;
                }
            }
            done_16?;
            call(
                world,
                "builtins:delattr",
                Args::new([this.clone(), text("_serializer")]),
            )
            .await?;
            call(
                world,
                "builtins:delattr",
                Args::new([this.clone(), text("_emitter")]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await?;
        done_10?;
        if world.is_true(&transform).await? {
            let mut val = world.call(&stream, "getvalue", Args::default()).await?;
            if world.is_true(&world.get(&this, "encoding").await?).await? {
                val = world
                    .call(
                        &val,
                        "decode",
                        Args::new([world.get(&this, "encoding").await?]),
                    )
                    .await?;
            }
            if fstream.is_none() {
                world
                    .call(&transform, "__call__", Args::new([val.clone()]))
                    .await?;
            } else {
                world
                    .call(
                        &fstream,
                        "write",
                        Args::new([world
                            .call(&transform, "__call__", Args::new([val.clone()]))
                            .await?]),
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:YAML.get_serializer_representer_emitter`
fn yaml_get_serializer_representer_emitter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let stream = locals.take("stream");
        let tlca = locals.take("tlca");
        if !is_same(
            &world.get(&this, "Emitter").await?,
            &world.look_up("ruamel.yaml.main:CEmitter").await?,
        ) {
            if world.get(&this, "Serializer").await?.is_none() {
                world
                    .set(
                        &this,
                        "Serializer",
                        world
                            .get(
                                &world.look_up("ruamel.yaml.main:ruamel").await?,
                                "yaml.serializer.Serializer",
                            )
                            .await?,
                    )
                    .await?;
            }
            let new_1 = stream.clone();
            world
                .set(&world.get(&this, "emitter").await?, "stream", new_1)
                .await?;
            let new_2 = tlca.clone();
            world
                .set(
                    &world.get(&this, "emitter").await?,
                    "top_level_colon_align",
                    new_2,
                )
                .await?;
            if !world.get(&this, "scalar_after_indicator").await?.is_none() {
                let new_3 = world.get(&this, "scalar_after_indicator").await?;
                world
                    .set(
                        &world.get(&this, "emitter").await?,
                        "scalar_after_indicator",
                        new_3,
                    )
                    .await?;
            }
            return Ok(Val::tuple([
                world.get(&this, "serializer").await?,
                world.get(&this, "representer").await?,
                world.get(&this, "emitter").await?,
            ]));
        }
        if !world.get(&this, "Serializer").await?.is_none() {
            world
                .set(
                    &this,
                    "Emitter",
                    world
                        .get(
                            &world.look_up("ruamel.yaml.main:ruamel").await?,
                            "yaml.emitter.Emitter",
                        )
                        .await?,
                )
                .await?;
            let new_4 = stream.clone();
            world
                .set(&world.get(&this, "emitter").await?, "stream", new_4)
                .await?;
            let new_5 = tlca.clone();
            world
                .set(
                    &world.get(&this, "emitter").await?,
                    "top_level_colon_align",
                    new_5,
                )
                .await?;
            if !world.get(&this, "scalar_after_indicator").await?.is_none() {
                let new_6 = world.get(&this, "scalar_after_indicator").await?;
                world
                    .set(
                        &world.get(&this, "emitter").await?,
                        "scalar_after_indicator",
                        new_6,
                    )
                    .await?;
            }
            return Ok(Val::tuple([
                world.get(&this, "serializer").await?,
                world.get(&this, "representer").await?,
                world.get(&this, "emitter").await?,
            ]));
        }
        let _rslvr = if contains(world, &world.get(&this, "typ").await?, &text("base")).await? {
            world
                .get(
                    &world.look_up("ruamel.yaml.main:ruamel").await?,
                    "yaml.resolver.BaseResolver",
                )
                .await?
        } else {
            world
                .get(
                    &world.look_up("ruamel.yaml.main:ruamel").await?,
                    "yaml.resolver.Resolver",
                )
                .await?
        };
        Err(raised(
            world,
            &call(
                world,
                "builtins:ImportError",
                Args::new([text("No module named _ruamel_yaml")]),
            )
            .await?,
        )
        .await)
    })
}

/// `ruamel.yaml.main:YAML.map`
fn yaml_map(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let kw = locals.take("kw");
        if contains(world, &world.get(&this, "typ").await?, &text("rt")).await? {
            return call(
                world,
                "ruamel.yaml.main:CommentedMap",
                Args::default().all_named(&kw, world).await?,
            )
            .await;
        } else {
            return call(
                world,
                "builtins:dict",
                Args::default().all_named(&kw, world).await?,
            )
            .await;
        }
    })
}

/// `ruamel.yaml.main:YAML.seq`
fn yaml_seq(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let args_ = locals.take("args");
        if contains(world, &world.get(&this, "typ").await?, &text("rt")).await? {
            return call(
                world,
                "ruamel.yaml.main:CommentedSeq",
                Args::default().all(&args_, world).await?,
            )
            .await;
        } else {
            return call(
                world,
                "builtins:list",
                Args::default().all(&args_, world).await?,
            )
            .await;
        }
    })
}

/// `ruamel.yaml.main:YAML.official_plug_ins`
fn yaml_official_plug_ins(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut bd = Val::None;
        let mut done_1 = block(async {
            bd = call(
                world,
                "posixpath:dirname",
                Args::new([world.look_up("ruamel.yaml.main:__file__").await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:NameError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(list(vec![])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let gpbd = call(
            world,
            "posixpath:dirname",
            Args::new([call(world, "posixpath:dirname", Args::new([bd.clone()])).await?]),
        )
        .await?;
        let res = list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(
                world,
                &call(
                    world,
                    "glob:glob",
                    Args::new([op(world, Op::Add, &bd, &text("/*/__plug_in__.py")).await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let x = thing_5;
                all_3.push(
                    item(
                        world,
                        &world
                            .call(&x, "replace", Args::new([gpbd.clone(), text("")]))
                            .await?,
                        &slice(world, Val::Int(1), Val::Int(-3), Val::None).await?,
                    )
                    .await?,
                );
            }
            all_3
        });
        Ok(res.clone())
    })
}

/// `ruamel.yaml.main:YAML.register_class`
fn yaml_register_class(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let cls = locals.shared("cls");
        let tag = Shared::of(
            call(
                world,
                "builtins:getattr",
                Args::new([
                    cls.get(),
                    text("yaml_tag"),
                    op(
                        world,
                        Op::Add,
                        &text("!"),
                        &world.get(&cls.get(), "__name__").await?,
                    )
                    .await?,
                ]),
            )
            .await?,
        );
        let mut done_1 = block(async {
            world
                .call(
                    &world.get(&this, "representer").await?,
                    "add_representer",
                    Args::new([cls.get(), world.get(&cls.get(), "to_yaml").await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async {
                    let t_y = world.closure(
                        "ruamel.yaml.main:YAML.register_class.<locals>.t_y",
                        &[],
                        yaml_register_class_t_y,
                        vec![
                            Param {
                                name: "representer",
                                kind: "",
                                default: None,
                            },
                            Param {
                                name: "data",
                                kind: "",
                                default: None,
                            },
                        ],
                        &[("cls", &cls), ("tag", &tag)],
                    );
                    world
                        .call(
                            &world.get(&this, "representer").await?,
                            "add_representer",
                            Args::new([cls.get(), t_y.clone()]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        let mut done_3 = block(async {
            world
                .call(
                    &world.get(&this, "constructor").await?,
                    "add_constructor",
                    Args::new([tag.get(), world.get(&cls.get(), "from_yaml").await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:AttributeError")?).await? {
                done_3 = block(async {
                    let f_y = world.closure(
                        "ruamel.yaml.main:YAML.register_class.<locals>.f_y",
                        &[],
                        yaml_register_class_f_y,
                        vec![
                            Param {
                                name: "constructor",
                                kind: "",
                                default: None,
                            },
                            Param {
                                name: "node",
                                kind: "",
                                default: None,
                            },
                        ],
                        &[("cls", &cls)],
                    );
                    world
                        .call(
                            &world.get(&this, "constructor").await?,
                            "add_constructor",
                            Args::new([tag.get(), f_y.clone()]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_3?;
        Ok(cls.get())
    })
}

/// `ruamel.yaml.main:YAML.register_class.<locals>.t_y`
fn yaml_register_class_t_y(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let representer = locals.take("representer");
        let data = locals.take("data");
        let cls = locals.shared("cls");
        let tag = locals.shared("tag");
        world
            .call(
                &representer,
                "represent_yaml_object",
                Args::new([tag.get(), data.clone(), cls.get()]).with(
                    "flow_style",
                    world.get(&representer, "default_flow_style").await?,
                ),
            )
            .await
    })
}

/// `ruamel.yaml.main:YAML.register_class.<locals>.f_y`
fn yaml_register_class_f_y(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let constructor = locals.take("constructor");
        let node = locals.take("node");
        let cls = locals.shared("cls");
        world
            .call(
                &constructor,
                "construct_yaml_object",
                Args::new([node.clone(), cls.get()]),
            )
            .await
    })
}

/// `ruamel.yaml.main:YAML.__enter__`
fn yaml_enter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .set(
                &this,
                "_context_manager",
                call(
                    world,
                    "ruamel.yaml.main:YAMLContextManager",
                    Args::new([this.clone()]),
                )
                .await?,
            )
            .await?;
        Ok(this.clone())
    })
}

/// `ruamel.yaml.main:YAML.__exit__`
fn yaml_exit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let typ = locals.take("typ");
        if world.is_true(&typ).await? {
            call(
                world,
                "ruamel.yaml.main:nprint",
                Args::new([text("typ"), typ.clone()]),
            )
            .await?;
        }
        world
            .call(
                &world.get(&this, "_context_manager").await?,
                "teardown_output",
                Args::default(),
            )
            .await?;
        world.set(&this, "_context_manager", Val::None).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:YAML._indent`
fn yaml_indent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mapping = locals.take("mapping");
        let sequence = locals.take("sequence");
        let offset = locals.take("offset");
        if !mapping.is_none() {
            world.set(&this, "map_indent", mapping.clone()).await?;
        }
        if !sequence.is_none() {
            world
                .set(&this, "sequence_indent", sequence.clone())
                .await?;
        }
        if !offset.is_none() {
            world
                .set(&this, "sequence_dash_offset", offset.clone())
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:YAML.version`
fn yaml_version(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.get(&this, "_version").await
    })
}

/// `ruamel.yaml.main:YAML.version.setter`
fn yaml_version_setter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let val = locals.take("val");
        let mut sval = Val::None;
        if val.is_none() {
            world.set(&this, "_version", val.clone()).await?;
            return Ok(Val::None);
        } else if world
            .is_instance(&val, &world.name("builtins:str")?)
            .await?
        {
            sval = call(
                world,
                "builtins:tuple",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &world.call(&val, "split", Args::new([text(".")])).await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let x = thing_3;
                        all_1.push(call(world, "builtins:int", Args::new([x.clone()])).await?);
                    }
                    all_1
                })]),
            )
            .await?;
        } else if world
            .is_instance(
                &val,
                &Val::tuple([world.name("builtins:list")?, world.name("builtins:tuple")?]),
            )
            .await?
        {
            sval = call(
                world,
                "builtins:tuple",
                Args::new([list({
                    let mut all_4 = Vec::new();
                    let mut each_5 = Each::of(world, &val).await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let x = thing_6;
                        all_4.push(call(world, "builtins:int", Args::new([x.clone()])).await?);
                    }
                    all_4
                })]),
            )
            .await?;
        } else if world
            .is_instance(&val, &world.look_up("ruamel.yaml.main:Version").await?)
            .await?
        {
            sval = Val::tuple([
                world.get(&val, "major").await?,
                world.get(&val, "minor").await?,
            ]);
        } else {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:TypeError",
                    Args::new([{
                        let mut shown_7 = String::new();
                        shown_7.push_str("unknown version type ");
                        shown_7 += &shown(
                            world,
                            &call(world, "builtins:type", Args::new([val.clone()])).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_7)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if !(equal(
            world,
            &call(world, "builtins:len", Args::new([sval.clone()])).await?,
            &Val::Int(2),
        )
        .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:AssertionError",
                    Args::new([{
                        let mut shown_9 = String::new();
                        shown_9.push_str("version can only have major.minor, got ");
                        shown_9 += &shown(world, &val, ' ', "").await?;
                        Val::from(shown_9)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if !(equal(
            world,
            &item(world, &sval, &Val::Int(0)).await?,
            &Val::Int(1),
        )
        .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:AssertionError",
                    Args::new([{
                        let mut shown_11 = String::new();
                        shown_11.push_str("version major part can only be 1, got ");
                        shown_11 += &shown(world, &val, ' ', "").await?;
                        Val::from(shown_11)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if !(contains(
            world,
            &list(vec![Val::Int(1), Val::Int(2)]),
            &item(world, &sval, &Val::Int(1)).await?,
        )
        .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:AssertionError",
                    Args::new([{
                        let mut shown_13 = String::new();
                        shown_13.push_str("version minor part can only be 2 or 1, got ");
                        shown_13 += &shown(world, &val, ' ', "").await?;
                        Val::from(shown_13)
                    }]),
                )
                .await?,
            )
            .await);
        }
        world.set(&this, "_version", sval.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:YAML.tags`
fn yaml_tags(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.get(&this, "_tags").await
    })
}

/// `ruamel.yaml.main:YAML.tags.setter`
fn yaml_tags_setter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let val = locals.take("val");
        world.set(&this, "_tags", val.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:YAML.indent`
fn yaml_indent_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.get(&this, "_indent").await
    })
}

/// `ruamel.yaml.main:YAML.indent.setter`
fn yaml_indent_setter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let val = locals.take("val");
        world.set(&this, "old_indent", val.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:YAML.block_seq_indent`
fn yaml_block_seq_indent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.get(&this, "sequence_dash_offset").await
    })
}

/// `ruamel.yaml.main:YAML.block_seq_indent.setter`
fn yaml_block_seq_indent_setter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let val = locals.take("val");
        world
            .set(&this, "sequence_dash_offset", val.clone())
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:YAML.compact`
fn yaml_compact(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let seq_seq = locals.take("seq_seq");
        let seq_map = locals.take("seq_map");
        world.set(&this, "compact_seq_seq", seq_seq.clone()).await?;
        world.set(&this, "compact_seq_map", seq_map.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:YAMLContextManager.__init__`
fn yamlcontext_manager_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let yaml = locals.take("yaml");
        let transform = locals.take("transform");
        world.set(&this, "_yaml", yaml.clone()).await?;
        world.set(&this, "_output_inited", Val::Bool(false)).await?;
        world.set(&this, "_output_path", Val::None).await?;
        world
            .set(&this, "_output", world.get(&this, "_yaml._output").await?)
            .await?;
        world.set(&this, "_transform", transform.clone()).await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([world.get(&this, "_output").await?, text("write")]),
                )
                .await?,
            )
            .await?)
            && world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([world.get(&this, "_output").await?, text("open")]),
                    )
                    .await?,
                )
                .await?
        {
            world
                .set(&this, "_output_path", world.get(&this, "_output").await?)
                .await?;
            world
                .set(
                    &this,
                    "_output",
                    world
                        .call(
                            &world.get(&this, "_output_path").await?,
                            "open",
                            Args::new([text("w")]),
                        )
                        .await?,
                )
                .await?;
        }
        if !world.get(&this, "_transform").await?.is_none() {
            world
                .set(&this, "_fstream", world.get(&this, "_output").await?)
                .await?;
            if world.get(&this, "_yaml.encoding").await?.is_none() {
                world
                    .set(
                        &this,
                        "_output",
                        call(world, "ruamel.yaml.main:StringIO", Args::default()).await?,
                    )
                    .await?;
            } else {
                world
                    .set(
                        &this,
                        "_output",
                        call(world, "ruamel.yaml.main:BytesIO", Args::default()).await?,
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:YAMLContextManager.teardown_output`
fn yamlcontext_manager_teardown_output(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(&world.get(&this, "_output_inited").await?)
            .await?
        {
            world
                .call(
                    &world.get(&this, "_yaml.serializer").await?,
                    "close",
                    Args::default(),
                )
                .await?;
        } else {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            world
                .call(
                    &world.get(&this, "_yaml.emitter").await?,
                    "dispose",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async {
                    return Err(error_2.clone());
                })
                .await;
            }
        }
        done_1?;
        let mut done_3 = block(async {
            call(
                world,
                "builtins:delattr",
                Args::new([world.get(&this, "_yaml").await?, text("_serializer")]),
            )
            .await?;
            call(
                world,
                "builtins:delattr",
                Args::new([world.get(&this, "_yaml").await?, text("_emitter")]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:AttributeError")?).await? {
                done_3 = block(async {
                    return Err(error_4.clone());
                })
                .await;
            }
        }
        done_3?;
        if world
            .is_true(&world.get(&this, "_transform").await?)
            .await?
        {
            let mut val = world
                .call(
                    &world.get(&this, "_output").await?,
                    "getvalue",
                    Args::default(),
                )
                .await?;
            if world
                .is_true(&world.get(&this, "_yaml.encoding").await?)
                .await?
            {
                val = world
                    .call(
                        &val,
                        "decode",
                        Args::new([world.get(&this, "_yaml.encoding").await?]),
                    )
                    .await?;
            }
            if world.get(&this, "_fstream").await?.is_none() {
                world
                    .call(&this, "_transform", Args::new([val.clone()]))
                    .await?;
            } else {
                world
                    .call(
                        &world.get(&this, "_fstream").await?,
                        "write",
                        Args::new([world
                            .call(&this, "_transform", Args::new([val.clone()]))
                            .await?]),
                    )
                    .await?;
                world
                    .call(
                        &world.get(&this, "_fstream").await?,
                        "flush",
                        Args::default(),
                    )
                    .await?;
                world
                    .set(&this, "_output", world.get(&this, "_fstream").await?)
                    .await?;
            }
        }
        if !world.get(&this, "_output_path").await?.is_none() {
            world
                .call(
                    &world.get(&this, "_output").await?,
                    "close",
                    Args::default(),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:YAMLContextManager.init_output`
fn yamlcontext_manager_init_output(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let first_data = locals.take("first_data");
        let mut tlca = Val::None;
        if matches!(
            world.get(&this, "_yaml.top_level_colon_align").await?,
            Val::Bool(true)
        ) {
            tlca = call(
                world,
                "builtins:max",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &first_data).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let x = thing_3;
                        all_1.push(
                            call(
                                world,
                                "builtins:len",
                                Args::new([
                                    call(world, "builtins:str", Args::new([x.clone()])).await?
                                ]),
                            )
                            .await?,
                        );
                    }
                    all_1
                })]),
            )
            .await?;
        } else {
            tlca = world.get(&this, "_yaml.top_level_colon_align").await?;
        }
        world
            .call(
                &world.get(&this, "_yaml").await?,
                "get_serializer_representer_emitter",
                Args::new([world.get(&this, "_output").await?, tlca.clone()]),
            )
            .await?;
        world
            .call(
                &world.get(&this, "_yaml.serializer").await?,
                "open",
                Args::default(),
            )
            .await?;
        world.set(&this, "_output_inited", Val::Bool(true)).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:YAMLContextManager.dump`
fn yamlcontext_manager_dump(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let data = locals.take("data");
        if !(world
            .is_true(&world.get(&this, "_output_inited").await?)
            .await?)
        {
            world
                .call(&this, "init_output", Args::new([data.clone()]))
                .await?;
        }
        let mut done_1 = block(async {
            world
                .call(
                    &world.get(&this, "_yaml.representer").await?,
                    "represent",
                    Args::new([data.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async {
                    return Err(error_2.clone());
                })
                .await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:yaml_object`
fn yaml_object(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let yml = locals.shared("yml");
        let yo_deco = world.closure(
            "ruamel.yaml.main:yaml_object.<locals>.yo_deco",
            &[],
            yaml_object_yo_deco,
            vec![Param {
                name: "cls",
                kind: "",
                default: None,
            }],
            &[("yml", &yml)],
        );
        Ok(yo_deco.clone())
    })
}

/// `ruamel.yaml.main:yaml_object.<locals>.yo_deco`
fn yaml_object_yo_deco(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.shared("cls");
        let yml = locals.shared("yml");
        let tag = Shared::of(
            call(
                world,
                "builtins:getattr",
                Args::new([
                    cls.get(),
                    text("yaml_tag"),
                    op(
                        world,
                        Op::Add,
                        &text("!"),
                        &world.get(&cls.get(), "__name__").await?,
                    )
                    .await?,
                ]),
            )
            .await?,
        );
        let mut done_1 = block(async {
            world
                .call(
                    &world.get(&yml.get(), "representer").await?,
                    "add_representer",
                    Args::new([cls.get(), world.get(&cls.get(), "to_yaml").await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async {
                    let t_y = world.closure(
                        "ruamel.yaml.main:yaml_object.<locals>.yo_deco.<locals>.t_y",
                        &[],
                        yaml_object_yo_deco_t_y,
                        vec![
                            Param {
                                name: "representer",
                                kind: "",
                                default: None,
                            },
                            Param {
                                name: "data",
                                kind: "",
                                default: None,
                            },
                        ],
                        &[("cls", &cls), ("tag", &tag)],
                    );
                    world
                        .call(
                            &world.get(&yml.get(), "representer").await?,
                            "add_representer",
                            Args::new([cls.get(), t_y.clone()]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        let mut done_3 = block(async {
            world
                .call(
                    &world.get(&yml.get(), "constructor").await?,
                    "add_constructor",
                    Args::new([tag.get(), world.get(&cls.get(), "from_yaml").await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:AttributeError")?).await? {
                done_3 = block(async {
                    let f_y = world.closure(
                        "ruamel.yaml.main:yaml_object.<locals>.yo_deco.<locals>.f_y",
                        &[],
                        yaml_object_yo_deco_f_y,
                        vec![
                            Param {
                                name: "constructor",
                                kind: "",
                                default: None,
                            },
                            Param {
                                name: "node",
                                kind: "",
                                default: None,
                            },
                        ],
                        &[("cls", &cls)],
                    );
                    world
                        .call(
                            &world.get(&yml.get(), "constructor").await?,
                            "add_constructor",
                            Args::new([tag.get(), f_y.clone()]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_3?;
        Ok(cls.get())
    })
}

/// `ruamel.yaml.main:yaml_object.<locals>.yo_deco.<locals>.t_y`
fn yaml_object_yo_deco_t_y(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let representer = locals.take("representer");
        let data = locals.take("data");
        let cls = locals.shared("cls");
        let tag = locals.shared("tag");
        world
            .call(
                &representer,
                "represent_yaml_object",
                Args::new([tag.get(), data.clone(), cls.get()]).with(
                    "flow_style",
                    world.get(&representer, "default_flow_style").await?,
                ),
            )
            .await
    })
}

/// `ruamel.yaml.main:yaml_object.<locals>.yo_deco.<locals>.f_y`
fn yaml_object_yo_deco_f_y(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let constructor = locals.take("constructor");
        let node = locals.take("node");
        let cls = locals.shared("cls");
        world
            .call(
                &constructor,
                "construct_yaml_object",
                Args::new([node.clone(), cls.get()]),
            )
            .await
    })
}

/// `ruamel.yaml.main:warn_deprecation`
fn warn_deprecation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fun = locals.take("fun");
        let method = locals.take("method");
        let arg = locals.take("arg");
        call(
            world,
            "warnings:warn",
            Args::new([
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("\n");
                    shown_1 += &shown(world, &fun, ' ', "").await?;
                    shown_1.push_str(" will be removed, use\n\n  yaml=YAML(");
                    shown_1 += &shown(world, &arg, ' ', "").await?;
                    shown_1.push_str(")\n  yaml.");
                    shown_1 += &shown(world, &method, ' ', "").await?;
                    shown_1.push_str("(...)\n\ninstead");
                    Val::from(shown_1)
                },
                world.name("builtins:PendingDeprecationWarning")?,
            ])
            .with("stacklevel", Val::Int(3)),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:error_deprecation`
fn error_deprecation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fun = locals.take("fun");
        let method = locals.take("method");
        let arg = locals.take("arg");
        let comment = locals.take("comment");
        let inspect = world.look_up("inspect").await?;
        let mut s = {
            let mut shown_1 = String::new();
            shown_1.push_str("\n\"");
            shown_1 += &shown(world, &fun, ' ', "").await?;
            shown_1.push_str("()\" has been removed, use\n\n  yaml = YAML(");
            shown_1 += &shown(world, &arg, ' ', "").await?;
            shown_1.push_str(")\n  yaml.");
            shown_1 += &shown(world, &method, ' ', "").await?;
            shown_1.push_str("(...)\n\n");
            shown_1 += &shown(world, &comment, ' ', "").await?;
            Val::from(shown_1)
        };
        let mut done_2 = block(async {
            let info = world
                .call(
                    &inspect,
                    "getframeinfo",
                    Args::new([item(
                        world,
                        &item(
                            world,
                            &world.call(&inspect, "stack", Args::default()).await?,
                            &Val::Int(2),
                        )
                        .await?,
                        &Val::Int(0),
                    )
                    .await?]),
                )
                .await?;
            let context = if world.get(&info, "code_context").await?.is_none() {
                text("")
            } else {
                world
                    .call(
                        &text(""),
                        "join",
                        Args::new([world.get(&info, "code_context").await?]),
                    )
                    .await?
            };
            s = change(world, Op::Add, &s, &{
                let mut shown_3 = String::new();
                shown_3.push_str(" file \"");
                shown_3 += &shown(world, &world.get(&info, "filename").await?, ' ', "").await?;
                shown_3.push_str("\", line ");
                shown_3 += &shown(world, &world.get(&info, "lineno").await?, ' ', "").await?;
                shown_3.push_str("\n\n");
                shown_3 += &shown(world, &context, ' ', "").await?;
                Val::from(shown_3)
            })
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_2 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_4.clone());
                done_2 = block(async {
                    let _unused = e.clone();
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_2?;
        s = change(world, Op::Add, &s, &text("\n")).await?;
        if ordered(
            world,
            &world.look_up("sys:version_info").await?,
            &Val::tuple([Val::Int(3), Val::Int(10)]),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(world, "builtins:AttributeError", Args::new([s.clone()])).await?,
            )
            .await);
        } else {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:AttributeError",
                    Args::new([s.clone()]).with("name", Val::None),
                )
                .await?,
            )
            .await);
        }
    })
}

/// `ruamel.yaml.main:scan`
fn scan(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "ruamel.yaml.main:error_deprecation",
            Args::new([text("scan"), text("scan")])
                .with(
                    "arg",
                    world.look_up("ruamel.yaml.main:_error_dep_arg").await?,
                )
                .with(
                    "comment",
                    world.look_up("ruamel.yaml.main:_error_dep_comment").await?,
                ),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:parse`
fn parse(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "ruamel.yaml.main:error_deprecation",
            Args::new([text("parse"), text("parse")])
                .with(
                    "arg",
                    world.look_up("ruamel.yaml.main:_error_dep_arg").await?,
                )
                .with(
                    "comment",
                    world.look_up("ruamel.yaml.main:_error_dep_comment").await?,
                ),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:compose`
fn compose(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "ruamel.yaml.main:error_deprecation",
            Args::new([text("compose"), text("compose")])
                .with(
                    "arg",
                    world.look_up("ruamel.yaml.main:_error_dep_arg").await?,
                )
                .with(
                    "comment",
                    world.look_up("ruamel.yaml.main:_error_dep_comment").await?,
                ),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:compose_all`
fn compose_all(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "ruamel.yaml.main:error_deprecation",
            Args::new([text("compose"), text("compose")])
                .with(
                    "arg",
                    world.look_up("ruamel.yaml.main:_error_dep_arg").await?,
                )
                .with(
                    "comment",
                    world.look_up("ruamel.yaml.main:_error_dep_comment").await?,
                ),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:load`
fn load(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "ruamel.yaml.main:error_deprecation",
            Args::new([text("load"), text("load")])
                .with(
                    "arg",
                    world.look_up("ruamel.yaml.main:_error_dep_arg").await?,
                )
                .with(
                    "comment",
                    world.look_up("ruamel.yaml.main:_error_dep_comment").await?,
                ),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:load_all`
fn load_all(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "ruamel.yaml.main:error_deprecation",
            Args::new([text("load_all"), text("load_all")])
                .with(
                    "arg",
                    world.look_up("ruamel.yaml.main:_error_dep_arg").await?,
                )
                .with(
                    "comment",
                    world.look_up("ruamel.yaml.main:_error_dep_comment").await?,
                ),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:safe_load`
fn safe_load(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "ruamel.yaml.main:error_deprecation",
            Args::new([text("safe_load"), text("load")]).with("arg", text("typ='safe', pure=True")),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:safe_load_all`
fn safe_load_all(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "ruamel.yaml.main:error_deprecation",
            Args::new([text("safe_load_all"), text("load_all")])
                .with("arg", text("typ='safe', pure=True")),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:round_trip_load`
fn round_trip_load(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "ruamel.yaml.main:error_deprecation",
            Args::new([text("round_trip_load_all"), text("load")]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:round_trip_load_all`
fn round_trip_load_all(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "ruamel.yaml.main:error_deprecation",
            Args::new([text("round_trip_load_all"), text("load_all")]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:emit`
fn emit(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "ruamel.yaml.main:error_deprecation",
            Args::new([text("emit"), text("emit")]).with("arg", text("typ='safe', pure=True")),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:serialize_all`
fn serialize_all(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "ruamel.yaml.main:error_deprecation",
            Args::new([text("serialize_all"), text("serialize_all")])
                .with("arg", text("typ='safe', pure=True")),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:serialize`
fn serialize(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "ruamel.yaml.main:error_deprecation",
            Args::new([text("serialize"), text("serialize")])
                .with("arg", text("typ='safe', pure=True")),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:dump_all`
fn dump_all(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "ruamel.yaml.main:error_deprecation",
            Args::new([text("dump_all"), text("dump_all")])
                .with("arg", text("typ='unsafe', pure=True")),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:dump`
fn dump(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "ruamel.yaml.main:error_deprecation",
            Args::new([text("dump"), text("dump")]).with("arg", text("typ='unsafe', pure=True")),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:safe_dump`
fn safe_dump(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "ruamel.yaml.main:error_deprecation",
            Args::new([text("safe_dump"), text("dump")]).with("arg", text("typ='safe', pure=True")),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:round_trip_dump`
fn round_trip_dump(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut allow_unicode = locals.take("allow_unicode");
        allow_unicode = if allow_unicode.is_none() {
            Val::Bool(true)
        } else {
            allow_unicode.clone()
        };
        call(
            world,
            "ruamel.yaml.main:error_deprecation",
            Args::new([text("round_trip_dump"), text("dump")]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:add_implicit_resolver`
fn add_implicit_resolver(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tag = locals.take("tag");
        let regexp = locals.take("regexp");
        let first = locals.take("first");
        let loader = locals.take("Loader");
        let dumper = locals.take("Dumper");
        let resolver = locals.take("resolver");
        if loader.is_none() && dumper.is_none() {
            world
                .call(
                    &resolver,
                    "add_implicit_resolver",
                    Args::new([tag.clone(), regexp.clone(), first.clone()]),
                )
                .await?;
            return Ok(Val::None);
        }
        if world.is_true(&loader).await? {
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([loader.clone(), text("add_implicit_resolver")]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &loader,
                        "add_implicit_resolver",
                        Args::new([tag.clone(), regexp.clone(), first.clone()]),
                    )
                    .await?;
            } else if world
                .is_true(
                    &call(
                        world,
                        "builtins:issubclass",
                        Args::new([
                            loader.clone(),
                            Val::tuple([
                                world.look_up("ruamel.yaml.main:BaseLoader").await?,
                                world.look_up("ruamel.yaml.main:SafeLoader").await?,
                                world
                                    .get(
                                        &world.look_up("ruamel.yaml.main:ruamel").await?,
                                        "yaml.loader.Loader",
                                    )
                                    .await?,
                                world.look_up("ruamel.yaml.main:RoundTripLoader").await?,
                            ]),
                        ]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &world.look_up("ruamel.yaml.main:Resolver").await?,
                        "add_implicit_resolver",
                        Args::new([tag.clone(), regexp.clone(), first.clone()]),
                    )
                    .await?;
            } else {
                return Err(raised(world, &world.name("builtins:NotImplementedError")?).await);
            }
        }
        if world.is_true(&dumper).await? {
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([dumper.clone(), text("add_implicit_resolver")]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &dumper,
                        "add_implicit_resolver",
                        Args::new([tag.clone(), regexp.clone(), first.clone()]),
                    )
                    .await?;
            } else if world
                .is_true(
                    &call(
                        world,
                        "builtins:issubclass",
                        Args::new([
                            dumper.clone(),
                            Val::tuple([
                                world.look_up("ruamel.yaml.main:BaseDumper").await?,
                                world.look_up("ruamel.yaml.main:SafeDumper").await?,
                                world
                                    .get(
                                        &world.look_up("ruamel.yaml.main:ruamel").await?,
                                        "yaml.dumper.Dumper",
                                    )
                                    .await?,
                                world.look_up("ruamel.yaml.main:RoundTripDumper").await?,
                            ]),
                        ]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &world.look_up("ruamel.yaml.main:Resolver").await?,
                        "add_implicit_resolver",
                        Args::new([tag.clone(), regexp.clone(), first.clone()]),
                    )
                    .await?;
            } else {
                return Err(raised(world, &world.name("builtins:NotImplementedError")?).await);
            }
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:add_path_resolver`
fn add_path_resolver(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tag = locals.take("tag");
        let path = locals.take("path");
        let kind = locals.take("kind");
        let loader = locals.take("Loader");
        let dumper = locals.take("Dumper");
        let resolver = locals.take("resolver");
        if loader.is_none() && dumper.is_none() {
            world
                .call(
                    &resolver,
                    "add_path_resolver",
                    Args::new([tag.clone(), path.clone(), kind.clone()]),
                )
                .await?;
            return Ok(Val::None);
        }
        if world.is_true(&loader).await? {
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([loader.clone(), text("add_path_resolver")]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &loader,
                        "add_path_resolver",
                        Args::new([tag.clone(), path.clone(), kind.clone()]),
                    )
                    .await?;
            } else if world
                .is_true(
                    &call(
                        world,
                        "builtins:issubclass",
                        Args::new([
                            loader.clone(),
                            Val::tuple([
                                world.look_up("ruamel.yaml.main:BaseLoader").await?,
                                world.look_up("ruamel.yaml.main:SafeLoader").await?,
                                world
                                    .get(
                                        &world.look_up("ruamel.yaml.main:ruamel").await?,
                                        "yaml.loader.Loader",
                                    )
                                    .await?,
                                world.look_up("ruamel.yaml.main:RoundTripLoader").await?,
                            ]),
                        ]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &world.look_up("ruamel.yaml.main:Resolver").await?,
                        "add_path_resolver",
                        Args::new([tag.clone(), path.clone(), kind.clone()]),
                    )
                    .await?;
            } else {
                return Err(raised(world, &world.name("builtins:NotImplementedError")?).await);
            }
        }
        if world.is_true(&dumper).await? {
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([dumper.clone(), text("add_path_resolver")]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &dumper,
                        "add_path_resolver",
                        Args::new([tag.clone(), path.clone(), kind.clone()]),
                    )
                    .await?;
            } else if world
                .is_true(
                    &call(
                        world,
                        "builtins:issubclass",
                        Args::new([
                            dumper.clone(),
                            Val::tuple([
                                world.look_up("ruamel.yaml.main:BaseDumper").await?,
                                world.look_up("ruamel.yaml.main:SafeDumper").await?,
                                world
                                    .get(
                                        &world.look_up("ruamel.yaml.main:ruamel").await?,
                                        "yaml.dumper.Dumper",
                                    )
                                    .await?,
                                world.look_up("ruamel.yaml.main:RoundTripDumper").await?,
                            ]),
                        ]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &world.look_up("ruamel.yaml.main:Resolver").await?,
                        "add_path_resolver",
                        Args::new([tag.clone(), path.clone(), kind.clone()]),
                    )
                    .await?;
            } else {
                return Err(raised(world, &world.name("builtins:NotImplementedError")?).await);
            }
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:add_constructor`
fn add_constructor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tag = locals.take("tag");
        let object_constructor = locals.take("object_constructor");
        let loader = locals.take("Loader");
        let constructor = locals.take("constructor");
        if loader.is_none() {
            world
                .call(
                    &constructor,
                    "add_constructor",
                    Args::new([tag.clone(), object_constructor.clone()]),
                )
                .await?;
        } else {
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([loader.clone(), text("add_constructor")]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &loader,
                        "add_constructor",
                        Args::new([tag.clone(), object_constructor.clone()]),
                    )
                    .await?;
                return Ok(Val::None);
            }
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:issubclass",
                        Args::new([
                            loader.clone(),
                            world.look_up("ruamel.yaml.main:BaseLoader").await?,
                        ]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &world.look_up("ruamel.yaml.main:BaseConstructor").await?,
                        "add_constructor",
                        Args::new([tag.clone(), object_constructor.clone()]),
                    )
                    .await?;
            } else if world
                .is_true(
                    &call(
                        world,
                        "builtins:issubclass",
                        Args::new([
                            loader.clone(),
                            world.look_up("ruamel.yaml.main:SafeLoader").await?,
                        ]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &world.look_up("ruamel.yaml.main:SafeConstructor").await?,
                        "add_constructor",
                        Args::new([tag.clone(), object_constructor.clone()]),
                    )
                    .await?;
            } else if world
                .is_true(
                    &call(
                        world,
                        "builtins:issubclass",
                        Args::new([loader.clone(), loader.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &world.look_up("ruamel.yaml.main:Constructor").await?,
                        "add_constructor",
                        Args::new([tag.clone(), object_constructor.clone()]),
                    )
                    .await?;
            } else if world
                .is_true(
                    &call(
                        world,
                        "builtins:issubclass",
                        Args::new([
                            loader.clone(),
                            world.look_up("ruamel.yaml.main:RoundTripLoader").await?,
                        ]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &world
                            .look_up("ruamel.yaml.main:RoundTripConstructor")
                            .await?,
                        "add_constructor",
                        Args::new([tag.clone(), object_constructor.clone()]),
                    )
                    .await?;
            } else {
                return Err(raised(world, &world.name("builtins:NotImplementedError")?).await);
            }
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:add_multi_constructor`
fn add_multi_constructor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tag_prefix = locals.take("tag_prefix");
        let multi_constructor = locals.take("multi_constructor");
        let loader = locals.take("Loader");
        let constructor = locals.take("constructor");
        if loader.is_none() {
            world
                .call(
                    &constructor,
                    "add_multi_constructor",
                    Args::new([tag_prefix.clone(), multi_constructor.clone()]),
                )
                .await?;
        } else {
            if false
                && world
                    .is_true(
                        &call(
                            world,
                            "builtins:hasattr",
                            Args::new([loader.clone(), text("add_multi_constructor")]),
                        )
                        .await?,
                    )
                    .await?
            {
                world
                    .call(
                        &loader,
                        "add_multi_constructor",
                        Args::new([tag_prefix.clone(), constructor.clone()]),
                    )
                    .await?;
                return Ok(Val::None);
            }
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:issubclass",
                        Args::new([
                            loader.clone(),
                            world.look_up("ruamel.yaml.main:BaseLoader").await?,
                        ]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &world.look_up("ruamel.yaml.main:BaseConstructor").await?,
                        "add_multi_constructor",
                        Args::new([tag_prefix.clone(), multi_constructor.clone()]),
                    )
                    .await?;
            } else if world
                .is_true(
                    &call(
                        world,
                        "builtins:issubclass",
                        Args::new([
                            loader.clone(),
                            world.look_up("ruamel.yaml.main:SafeLoader").await?,
                        ]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &world.look_up("ruamel.yaml.main:SafeConstructor").await?,
                        "add_multi_constructor",
                        Args::new([tag_prefix.clone(), multi_constructor.clone()]),
                    )
                    .await?;
            } else if world
                .is_true(
                    &call(
                        world,
                        "builtins:issubclass",
                        Args::new([
                            loader.clone(),
                            world
                                .get(
                                    &world.look_up("ruamel.yaml.main:ruamel").await?,
                                    "yaml.loader.Loader",
                                )
                                .await?,
                        ]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &world.look_up("ruamel.yaml.main:Constructor").await?,
                        "add_multi_constructor",
                        Args::new([tag_prefix.clone(), multi_constructor.clone()]),
                    )
                    .await?;
            } else if world
                .is_true(
                    &call(
                        world,
                        "builtins:issubclass",
                        Args::new([
                            loader.clone(),
                            world.look_up("ruamel.yaml.main:RoundTripLoader").await?,
                        ]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &world
                            .look_up("ruamel.yaml.main:RoundTripConstructor")
                            .await?,
                        "add_multi_constructor",
                        Args::new([tag_prefix.clone(), multi_constructor.clone()]),
                    )
                    .await?;
            } else {
                return Err(raised(world, &world.name("builtins:NotImplementedError")?).await);
            }
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:add_representer`
fn add_representer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data_type = locals.take("data_type");
        let object_representer = locals.take("object_representer");
        let dumper = locals.take("Dumper");
        let representer = locals.take("representer");
        if dumper.is_none() {
            world
                .call(
                    &representer,
                    "add_representer",
                    Args::new([data_type.clone(), object_representer.clone()]),
                )
                .await?;
        } else {
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([dumper.clone(), text("add_representer")]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &dumper,
                        "add_representer",
                        Args::new([data_type.clone(), object_representer.clone()]),
                    )
                    .await?;
                return Ok(Val::None);
            }
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:issubclass",
                        Args::new([
                            dumper.clone(),
                            world.look_up("ruamel.yaml.main:BaseDumper").await?,
                        ]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &world.look_up("ruamel.yaml.main:BaseRepresenter").await?,
                        "add_representer",
                        Args::new([data_type.clone(), object_representer.clone()]),
                    )
                    .await?;
            } else if world
                .is_true(
                    &call(
                        world,
                        "builtins:issubclass",
                        Args::new([
                            dumper.clone(),
                            world.look_up("ruamel.yaml.main:SafeDumper").await?,
                        ]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &world.look_up("ruamel.yaml.main:SafeRepresenter").await?,
                        "add_representer",
                        Args::new([data_type.clone(), object_representer.clone()]),
                    )
                    .await?;
            } else if world
                .is_true(
                    &call(
                        world,
                        "builtins:issubclass",
                        Args::new([dumper.clone(), dumper.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &world.look_up("ruamel.yaml.main:Representer").await?,
                        "add_representer",
                        Args::new([data_type.clone(), object_representer.clone()]),
                    )
                    .await?;
            } else if world
                .is_true(
                    &call(
                        world,
                        "builtins:issubclass",
                        Args::new([
                            dumper.clone(),
                            world.look_up("ruamel.yaml.main:RoundTripDumper").await?,
                        ]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &world
                            .look_up("ruamel.yaml.main:RoundTripRepresenter")
                            .await?,
                        "add_representer",
                        Args::new([data_type.clone(), object_representer.clone()]),
                    )
                    .await?;
            } else {
                return Err(raised(world, &world.name("builtins:NotImplementedError")?).await);
            }
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:add_multi_representer`
fn add_multi_representer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data_type = locals.take("data_type");
        let multi_representer = locals.take("multi_representer");
        let dumper = locals.take("Dumper");
        let representer = locals.take("representer");
        if dumper.is_none() {
            world
                .call(
                    &representer,
                    "add_multi_representer",
                    Args::new([data_type.clone(), multi_representer.clone()]),
                )
                .await?;
        } else {
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([dumper.clone(), text("add_multi_representer")]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &dumper,
                        "add_multi_representer",
                        Args::new([data_type.clone(), multi_representer.clone()]),
                    )
                    .await?;
                return Ok(Val::None);
            }
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:issubclass",
                        Args::new([
                            dumper.clone(),
                            world.look_up("ruamel.yaml.main:BaseDumper").await?,
                        ]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &world.look_up("ruamel.yaml.main:BaseRepresenter").await?,
                        "add_multi_representer",
                        Args::new([data_type.clone(), multi_representer.clone()]),
                    )
                    .await?;
            } else if world
                .is_true(
                    &call(
                        world,
                        "builtins:issubclass",
                        Args::new([
                            dumper.clone(),
                            world.look_up("ruamel.yaml.main:SafeDumper").await?,
                        ]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &world.look_up("ruamel.yaml.main:SafeRepresenter").await?,
                        "add_multi_representer",
                        Args::new([data_type.clone(), multi_representer.clone()]),
                    )
                    .await?;
            } else if world
                .is_true(
                    &call(
                        world,
                        "builtins:issubclass",
                        Args::new([dumper.clone(), dumper.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &world.look_up("ruamel.yaml.main:Representer").await?,
                        "add_multi_representer",
                        Args::new([data_type.clone(), multi_representer.clone()]),
                    )
                    .await?;
            } else if world
                .is_true(
                    &call(
                        world,
                        "builtins:issubclass",
                        Args::new([
                            dumper.clone(),
                            world.look_up("ruamel.yaml.main:RoundTripDumper").await?,
                        ]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &world
                            .look_up("ruamel.yaml.main:RoundTripRepresenter")
                            .await?,
                        "add_multi_representer",
                        Args::new([data_type.clone(), multi_representer.clone()]),
                    )
                    .await?;
            } else {
                return Err(raised(world, &world.name("builtins:NotImplementedError")?).await);
            }
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:YAMLObjectMetaclass.__init__`
fn yamlobject_metaclass_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let name = locals.take("name");
        let bases = locals.take("bases");
        let kwds = locals.take("kwds");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("ruamel.yaml.main:YAMLObjectMetaclass"),
                        cls.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([name.clone(), bases.clone(), kwds.clone()]),
            )
            .await?;
        if (contains(world, &kwds, &text("yaml_tag")).await?)
            && (!item(world, &kwds, &text("yaml_tag")).await?.is_none())
        {
            world
                .call(
                    &world.get(&cls, "yaml_constructor").await?,
                    "add_constructor",
                    Args::new([
                        world.get(&cls, "yaml_tag").await?,
                        world.get(&cls, "from_yaml").await?,
                    ]),
                )
                .await?;
            world
                .call(
                    &world.get(&cls, "yaml_representer").await?,
                    "add_representer",
                    Args::new([cls.clone(), world.get(&cls, "to_yaml").await?]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.main:YAMLObject.from_yaml`
fn yamlobject_from_yaml(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let constructor = locals.take("constructor");
        let node = locals.take("node");
        world
            .call(
                &constructor,
                "construct_yaml_object",
                Args::new([node.clone(), cls.clone()]),
            )
            .await
    })
}

/// `ruamel.yaml.main:YAMLObject.to_yaml`
fn yamlobject_to_yaml(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let representer = locals.take("representer");
        let data = locals.take("data");
        world
            .call(
                &representer,
                "represent_yaml_object",
                Args::new([
                    world.get(&cls, "yaml_tag").await?,
                    data.clone(),
                    cls.clone(),
                ])
                .with("flow_style", world.get(&cls, "yaml_flow_style").await?),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!("ruamel.yaml.main:YAML.__init__", yaml_init),
    code!("ruamel.yaml.main:YAML.reader", yaml_reader),
    code!("ruamel.yaml.main:YAML.scanner", yaml_scanner),
    code!("ruamel.yaml.main:YAML.parser", yaml_parser),
    code!("ruamel.yaml.main:YAML.composer", yaml_composer),
    code!("ruamel.yaml.main:YAML.constructor", yaml_constructor),
    code!("ruamel.yaml.main:YAML.resolver", yaml_resolver),
    code!("ruamel.yaml.main:YAML.emitter", yaml_emitter),
    code!("ruamel.yaml.main:YAML.serializer", yaml_serializer),
    code!("ruamel.yaml.main:YAML.representer", yaml_representer),
    code!("ruamel.yaml.main:YAML.scan", yaml_scan),
    code!("ruamel.yaml.main:YAML.parse", yaml_parse),
    code!("ruamel.yaml.main:YAML.compose", yaml_compose),
    code!("ruamel.yaml.main:YAML.compose_all", yaml_compose_all),
    code!("ruamel.yaml.main:YAML.load", yaml_load),
    code!("ruamel.yaml.main:YAML.load_all", yaml_load_all),
    code!(
        "ruamel.yaml.main:YAML.get_constructor_parser",
        yaml_get_constructor_parser
    ),
    code!("ruamel.yaml.main:YAML.emit", yaml_emit),
    code!("ruamel.yaml.main:YAML.serialize", yaml_serialize),
    code!("ruamel.yaml.main:YAML.serialize_all", yaml_serialize_all),
    code!("ruamel.yaml.main:YAML.dump", yaml_dump),
    code!("ruamel.yaml.main:YAML.dump_all", yaml_dump_all),
    code!("ruamel.yaml.main:YAML.Xdump_all", yaml_xdump_all),
    code!(
        "ruamel.yaml.main:YAML.get_serializer_representer_emitter",
        yaml_get_serializer_representer_emitter
    ),
    code!("ruamel.yaml.main:YAML.map", yaml_map),
    code!("ruamel.yaml.main:YAML.seq", yaml_seq),
    code!(
        "ruamel.yaml.main:YAML.official_plug_ins",
        yaml_official_plug_ins
    ),
    code!("ruamel.yaml.main:YAML.register_class", yaml_register_class),
    code!("ruamel.yaml.main:YAML.__enter__", yaml_enter),
    code!("ruamel.yaml.main:YAML.__exit__", yaml_exit),
    code!("ruamel.yaml.main:YAML._indent", yaml_indent),
    code!("ruamel.yaml.main:YAML.version", yaml_version),
    code!("ruamel.yaml.main:YAML.version.setter", yaml_version_setter),
    code!("ruamel.yaml.main:YAML.tags", yaml_tags),
    code!("ruamel.yaml.main:YAML.tags.setter", yaml_tags_setter),
    code!("ruamel.yaml.main:YAML.indent", yaml_indent_2),
    code!("ruamel.yaml.main:YAML.indent.setter", yaml_indent_setter),
    code!(
        "ruamel.yaml.main:YAML.block_seq_indent",
        yaml_block_seq_indent
    ),
    code!(
        "ruamel.yaml.main:YAML.block_seq_indent.setter",
        yaml_block_seq_indent_setter
    ),
    code!("ruamel.yaml.main:YAML.compact", yaml_compact),
    code!(
        "ruamel.yaml.main:YAMLContextManager.__init__",
        yamlcontext_manager_init
    ),
    code!(
        "ruamel.yaml.main:YAMLContextManager.teardown_output",
        yamlcontext_manager_teardown_output
    ),
    code!(
        "ruamel.yaml.main:YAMLContextManager.init_output",
        yamlcontext_manager_init_output
    ),
    code!(
        "ruamel.yaml.main:YAMLContextManager.dump",
        yamlcontext_manager_dump
    ),
    code!("ruamel.yaml.main:yaml_object", yaml_object),
    code!("ruamel.yaml.main:warn_deprecation", warn_deprecation),
    code!("ruamel.yaml.main:error_deprecation", error_deprecation),
    code!("ruamel.yaml.main:scan", scan),
    code!("ruamel.yaml.main:parse", parse),
    code!("ruamel.yaml.main:compose", compose),
    code!("ruamel.yaml.main:compose_all", compose_all),
    code!("ruamel.yaml.main:load", load),
    code!("ruamel.yaml.main:load_all", load_all),
    code!("ruamel.yaml.main:safe_load", safe_load),
    code!("ruamel.yaml.main:safe_load_all", safe_load_all),
    code!("ruamel.yaml.main:round_trip_load", round_trip_load),
    code!("ruamel.yaml.main:round_trip_load_all", round_trip_load_all),
    code!("ruamel.yaml.main:emit", emit),
    code!("ruamel.yaml.main:serialize_all", serialize_all),
    code!("ruamel.yaml.main:serialize", serialize),
    code!("ruamel.yaml.main:dump_all", dump_all),
    code!("ruamel.yaml.main:dump", dump),
    code!("ruamel.yaml.main:safe_dump", safe_dump),
    code!("ruamel.yaml.main:round_trip_dump", round_trip_dump),
    code!(
        "ruamel.yaml.main:add_implicit_resolver",
        add_implicit_resolver
    ),
    code!("ruamel.yaml.main:add_path_resolver", add_path_resolver),
    code!("ruamel.yaml.main:add_constructor", add_constructor),
    code!(
        "ruamel.yaml.main:add_multi_constructor",
        add_multi_constructor
    ),
    code!("ruamel.yaml.main:add_representer", add_representer),
    code!(
        "ruamel.yaml.main:add_multi_representer",
        add_multi_representer
    ),
    code!(
        "ruamel.yaml.main:YAMLObjectMetaclass.__init__",
        yamlobject_metaclass_init
    ),
    code!(
        "ruamel.yaml.main:YAMLObject.from_yaml",
        yamlobject_from_yaml
    ),
    code!("ruamel.yaml.main:YAMLObject.to_yaml", yamlobject_to_yaml),
];
